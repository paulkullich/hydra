//! Bounded, pure evaluator for checked Hydra terms. No I/O or external callbacks.
mod pattern;
mod text;
use hydra_wire::{Bundle, Expr, Float64, MAX_BYTES, MAX_CALLS, MAX_FUEL, Value};
use std::{collections::BTreeMap, rc::Rc, sync::Arc};

pub const MATH: &str = "c32dc50dc0247eb7b6191c9cc402fb3f3e4b3ac636c3018c21cea45278663318";
const MAX_DEPTH: u32 = 48;
// Syntax trees are deeper than application data. Scope the extra node
// depth to the compiler invocation, even when unwinding.
thread_local! { static NODE_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(MAX_DEPTH) }; }
struct RestoreDepth(u32);
impl Drop for RestoreDepth {
    fn drop(&mut self) {
        NODE_DEPTH.set(self.0);
    }
}
// Runtime call chains can traverse several checked definitions even when
// every expression and value is shallow. Bound calls separately from data.
const CALL_DEPTH: u32 = 128;
const LOADER_DEPTH: u32 = 1024;
thread_local! { static LOCAL_CALLS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
struct RestoreCalls(bool);
impl Drop for RestoreCalls {
    fn drop(&mut self) {
        LOCAL_CALLS.set(self.0);
    }
}

fn exhausted(kind: Limit, maximum: u64) -> Fault {
    if LOCAL_CALLS.get() {
        Fault::LimitExceeded(kind, maximum)
    } else {
        Fault::Limit
    }
}

fn library(name: &str) -> Option<&'static str> {
    match name {
        "hydra.core.lib.regex" => {
            Some("927e02727801d86e5186f7ed7e4eb48cd3b06435b8383c4e2e0b2ea544a1a713")
        }
        "hydra.core.lib.maps" => {
            Some("647babb4651610f397a21ea13d5ae9f42673fd210776586dfe798adf97893fc4")
        }
        "hydra.core.lib.sets" => {
            Some("1aeaf726fea183ce1c697ab2b642ab8404cc447d6147a8fb23fe90f5b47bd3d8")
        }
        "hydra.core.lib.math" => Some(MATH),
        "hydra.core.lib.literals" => {
            Some("39a3a175709c8c388b16e794907b9bf6347de1d5807d663d66c052527c3ad9aa")
        }
        "hydra.core.lib.optionals" => {
            Some("3d3563ddc16c6ae21303b45bffc80442f7c2865826acd3bc4a8106e19a7f35eb")
        }
        "hydra.core.lib.strings" => {
            Some("bc6f9d235a3b68195fb616c69b96dcf3d787959c521c71941a3d699f3459b8d9")
        }
        "hydra.core.lib.equality" => {
            Some("8c4bd7b27c6df2f66f653e181914330d94eff85611f32e411069657c808bab4a")
        }
        "hydra.core.lib.ordering" => {
            Some("c2abd708ea4305926d057bb048ff6e13992d1b71f9768401ee44a0f86db64f14")
        }
        "hydra.core.lib.eithers" => {
            Some("8cd8287ee111bb45b8f35b31aa860b4df4f2c4396c174584f92e8452a0a143f5")
        }
        "hydra.core.lib.lists" => {
            Some("050227426135c00becd6cd17c153765e3018087c7db99566406f2b4ca167f854")
        }
        "hydra.core.lib.logic" => {
            Some("bba22017e26789ce59d43ea573737140903a786ad0cd164affbc1581a108f11e")
        }
        "hydra.core.lib.pairs" => {
            Some("5184b8f8d6bd0e4b4a98db36b8939984e725fba41b0c0f2b771cd2ad389b5dda")
        }
        _ => None,
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Fault {
    Pin,
    Unsupported(String),
    Type,
    Limit,
    LimitExceeded(Limit, u64),
    Cycle,
}
type Result<T> = std::result::Result<T, Fault>;

/// Per-invocation logical costs. No arguments, results or process memory.
#[derive(Debug, Default)]
pub struct Usage {
    pub peak_bytes: usize,
    pub fuel_used: u64,
    pub peak_calls: u32,
    pub peak_stack_span: usize,
    pub limit: Option<Limit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Space,
    Fuel,
    Depth,
    ValueDepth,
    ExpressionDepth,
    Instructions,
    Arguments,
}
type Id = usize;
pub type ScalarKernel<'a, Target> = (Target, u64, &'a dyn Fn(i64) -> i64);

/// A prepared group of trusted scalar implementations. Bind once per program,
/// then borrow the dispatch callback for each invocation.
pub struct ScalarSlots {
    owner: Arc<()>,
    by_code: BTreeMap<Id, (usize, u64)>,
}

#[derive(Clone, Copy)]
pub enum Kernels<'a, Target> {
    Single(ScalarKernel<'a, Target>),
    Batch(&'a ScalarSlots, &'a dyn Fn(usize, i64) -> i64),
}
impl Kernels<'_, Id> {
    fn lookup(self, id: Id) -> Option<(usize, u64)> {
        match self {
            Self::Single((target, cost, _)) => (id == target).then_some((0, cost)),
            Self::Batch(slots, _) => slots.by_code.get(&id).copied(),
        }
    }
    fn run(self, slot: usize, x: i64) -> i64 {
        match self {
            Self::Single((_, _, f)) => f(x),
            Self::Batch(_, f) => f(slot, x),
        }
    }
}

type Labels = BTreeMap<String, Id>;

// Field order is canonical at both boundaries. A constructor owns one
// immutable layout, so each evaluated row needs only its value slots.
#[derive(PartialEq, Eq)]
struct Layout {
    name: String,
    fields: Box<[String]>,
}
impl Layout {
    fn from_fields<T>(name: &str, fields: &BTreeMap<String, T>) -> Arc<Self> {
        Arc::new(Self {
            name: name.to_owned(),
            fields: fields.keys().cloned().collect(),
        })
    }
}

enum Code {
    Literal(Value),
    Slot(usize, usize),
    Lambda(Id),
    Apply(Id, Id),
    Strict(Primitive, Id, Option<Id>),
    Let(Vec<Id>, Id),
    Pair(Id, Id),
    List(Vec<Id>),
    Record(Arc<Layout>, Box<[Id]>),
    Project(String, String),
    Inject(String, String, Id),
    Cases(String, Labels, Option<Id>),
    Either(bool, Id),
    Primitive(Primitive),
}
#[derive(Copy, Clone)]
enum Primitive {
    Parse32,
    PrintBoolean,
    PrintString,
    MapOptional,
    Difference,
    Matches,
    Singleton,
    Group,
    Bimap,
    OptApply,
    Uncons,
    Span,
    Partition,
    Signum,
    Odd,
    Even,
    Alter,
    MapValues,
    FilterValues,
    IndexEmpty,
    SetInsert,
    SetDelete,
    SetSingleton,
    Intersperse,
    Min,
    Max,
    Abs,
    SortBy,
    Insert,
    Lower,
    Upper,
    DropWhile,
    At,
    Filter,
    Distinct,
    ListBind,
    Sort,
    Zip,
    ZipWith,
    Parse64,
    BigTo32,
    I64ToBig,
    Div,
    Negate,
    Range,
    Givens,
    FromList,
    StringLength,
    EmptyMap,
    EmptySet,
    MapFromList,
    Lookup,
    MapMember,
    MapUnion,
    MapElems,
    MapToList,
    FindDefault,
    SetFromList,
    SetMember,
    SetToList,
    Mul,
    Second,
    Pair,
    SplitOn,
    ListMap,
    Flatten,
    Append,
    Head,
    Init,
    Last,
    Drop,
    FoldRight,
    OptBind,
    IsGiven,
    DefaultValue,
    Join,
    Concat,
    Concat2,
    Add,
    Sub,
    First,
    Bind,
    EitherMatch,
    EitherMapList,
    MapKeys,
    MapDelete,
    MapSize,
    OptionalList,
    IsLeft,
    IsRight,
    EmptyString,
    Map,
    Fold,
    Cons,
    If,
    Equal,
    Gte,
    Lte,
    And,
    Not,
    Take,
    Find,
    IsEmpty,
    Length,
    Member,
    Reverse,
    ToList,
    Or,
    Lt,
    Gt,
    Mod,
    Rem,
    IsNone,
    OptMap,
    OptMatch,
    ToBig,
    ToI64,
    Print32,
    Print64,
    PrintBigint,
    ParseFloat,
    ToBinary,
    FromBinary,
    Replicate,
    BigToDecimal,
    DecimalToBig,
    FloatToDecimal,
    DecimalToFloat,
    FloatAdd,
    FloatSub,
    FloatMul,
    Divide,
    Pow,
    Floor,
    Truncate,
}
impl Primitive {
    fn arity(self) -> usize {
        match self {
            Self::Parse32 | Self::PrintBoolean | Self::PrintString | Self::Group => 1,
            Self::Bimap | Self::Alter => 3,
            Self::SetSingleton => 1,
            Self::Uncons | Self::Signum | Self::Odd | Self::Even | Self::IndexEmpty => 1,
            Self::Abs
            | Self::Lower
            | Self::Upper
            | Self::IsLeft
            | Self::IsRight
            | Self::EmptyString => 1,
            Self::EitherMatch => 3,
            Self::MapKeys | Self::MapSize | Self::OptionalList => 1,
            Self::Insert => 3,
            Self::EmptyMap | Self::EmptySet => 0,
            Self::Distinct
            | Self::Sort
            | Self::Parse64
            | Self::BigTo32
            | Self::I64ToBig
            | Self::Negate
            | Self::Givens
            | Self::FromList
            | Self::StringLength
            | Self::MapFromList
            | Self::MapElems
            | Self::MapToList
            | Self::SetFromList
            | Self::SetToList => 1,
            Self::FindDefault | Self::ZipWith => 3,
            Self::First
            | Self::Second
            | Self::Not
            | Self::Concat
            | Self::Flatten
            | Self::Head
            | Self::Init
            | Self::Last
            | Self::IsGiven => 1,
            Self::IsEmpty
            | Self::Length
            | Self::Reverse
            | Self::ToList
            | Self::IsNone
            | Self::ToBig
            | Self::ToI64
            | Self::Print32
            | Self::Print64
            | Self::PrintBigint
            | Self::ParseFloat
            | Self::ToBinary
            | Self::FromBinary
            | Self::BigToDecimal
            | Self::DecimalToBig
            | Self::FloatToDecimal
            | Self::DecimalToFloat
            | Self::Floor
            | Self::Truncate => 1,
            Self::Fold | Self::FoldRight | Self::If | Self::OptMatch => 3,
            _ => 2,
        }
    }
    fn parse(s: &str) -> Result<Self> {
        Ok(match s {
            "hydra.core.lib.literals.parseInt32" => Self::Parse32,
            "hydra.core.lib.literals.parseFloat64" => Self::ParseFloat,
            "hydra.core.lib.literals.base64ToBinary" => Self::ToBinary,
            "hydra.core.lib.literals.binaryToBase64" => Self::FromBinary,
            "hydra.core.lib.lists.replicate" => Self::Replicate,
            "hydra.core.lib.literals.bigintToDecimal" => Self::BigToDecimal,
            "hydra.core.lib.literals.decimalToBigint" => Self::DecimalToBig,
            "hydra.core.lib.literals.float64ToDecimal" => Self::FloatToDecimal,
            "hydra.core.lib.literals.decimalToFloat64" => Self::DecimalToFloat,
            "hydra.core.lib.math.addFloat64" => Self::FloatAdd,
            "hydra.core.lib.math.subFloat64" => Self::FloatSub,
            "hydra.core.lib.math.mulFloat64" => Self::FloatMul,
            "hydra.core.lib.math.divide" => Self::Divide,
            "hydra.core.lib.math.pow" => Self::Pow,
            "hydra.core.lib.math.floor" => Self::Floor,
            "hydra.core.lib.math.truncate" => Self::Truncate,
            "hydra.core.lib.literals.printBoolean" => Self::PrintBoolean,
            "hydra.core.lib.literals.printString" => Self::PrintString,
            "hydra.core.lib.optionals.mapOptional" => Self::MapOptional,
            "hydra.core.lib.maps.difference" => Self::Difference,
            "hydra.core.lib.sets.difference" => Self::Difference,
            "hydra.core.lib.regex.matches" => Self::Matches,
            "hydra.core.lib.maps.singleton" => Self::Singleton,
            "hydra.core.lib.lists.group" => Self::Group,
            "hydra.core.lib.eithers.bimap" => Self::Bimap,
            "hydra.core.lib.optionals.apply" => Self::OptApply,
            "hydra.core.lib.lists.uncons" => Self::Uncons,
            "hydra.core.lib.lists.span" => Self::Span,
            "hydra.core.lib.lists.partition" => Self::Partition,
            "hydra.core.lib.math.signum" => Self::Signum,
            "hydra.core.lib.math.odd" => Self::Odd,
            "hydra.core.lib.math.even" => Self::Even,
            "hydra.core.lib.maps.alter" => Self::Alter,
            "hydra.core.lib.maps.map" => Self::MapValues,
            "hydra.core.lib.maps.filter" => Self::FilterValues,
            "hydra.core.lib.maps.isEmpty" | "hydra.core.lib.sets.isEmpty" => Self::IndexEmpty,
            "hydra.core.lib.sets.size" => Self::MapSize,
            "hydra.core.lib.sets.union" => Self::MapUnion,
            "hydra.core.lib.sets.insert" => Self::SetInsert,
            "hydra.core.lib.sets.delete" => Self::SetDelete,
            "hydra.core.lib.sets.singleton" => Self::SetSingleton,
            "hydra.core.lib.lists.intersperse" => Self::Intersperse,
            "hydra.core.lib.math.add" => Self::Add,
            "hydra.core.lib.math.mul" => Self::Mul,
            "hydra.core.lib.math.abs" => Self::Abs,
            "hydra.core.lib.math.max" | "hydra.core.lib.ordering.max" => Self::Max,
            "hydra.core.lib.math.min" | "hydra.core.lib.ordering.min" => Self::Min,
            "hydra.core.lib.lists.sortBy" => Self::SortBy,
            "hydra.core.lib.lists.dropWhile" => Self::DropWhile,
            "hydra.core.lib.maps.insert" => Self::Insert,
            "hydra.core.lib.strings.toLower" => Self::Lower,
            "hydra.core.lib.strings.toUpper" => Self::Upper,
            "hydra.core.lib.pairs.second" => Self::Second,
            "hydra.core.lib.pairs.pair" => Self::Pair,
            "hydra.core.lib.strings.splitOn" => Self::SplitOn,
            "hydra.core.lib.lists.map" => Self::ListMap,
            "hydra.core.lib.lists.at" => Self::At,
            "hydra.core.lib.lists.bind" => Self::ListBind,
            "hydra.core.lib.lists.distinct" => Self::Distinct,
            "hydra.core.lib.lists.filter" => Self::Filter,
            "hydra.core.lib.lists.sort" => Self::Sort,
            "hydra.core.lib.lists.zip" => Self::Zip,
            "hydra.core.lib.lists.zipWith" => Self::ZipWith,
            "hydra.core.lib.literals.parseInt64" => Self::Parse64,
            "hydra.core.lib.literals.bigintToInt32" => Self::BigTo32,
            "hydra.core.lib.literals.int64ToBigint" => Self::I64ToBig,
            "hydra.core.lib.math.div" => Self::Div,
            "hydra.core.lib.math.negate" => Self::Negate,
            "hydra.core.lib.math.range" => Self::Range,
            "hydra.core.lib.optionals.givens" => Self::Givens,
            "hydra.core.lib.strings.fromList" => Self::FromList,
            "hydra.core.lib.strings.length" => Self::StringLength,
            "hydra.core.lib.maps.empty" => Self::EmptyMap,
            "hydra.core.lib.sets.empty" => Self::EmptySet,
            "hydra.core.lib.maps.fromList" => Self::MapFromList,
            "hydra.core.lib.maps.lookup" => Self::Lookup,
            "hydra.core.lib.maps.findWithDefault" => Self::FindDefault,
            "hydra.core.lib.maps.member" => Self::MapMember,
            "hydra.core.lib.maps.union" => Self::MapUnion,
            "hydra.core.lib.maps.elems" => Self::MapElems,
            "hydra.core.lib.maps.toList" => Self::MapToList,
            "hydra.core.lib.sets.fromList" => Self::SetFromList,
            "hydra.core.lib.sets.member" => Self::SetMember,
            "hydra.core.lib.sets.toList" => Self::SetToList,
            "hydra.core.lib.lists.concat" => Self::Flatten,
            "hydra.core.lib.lists.concat2" => Self::Append,
            "hydra.core.lib.lists.head" => Self::Head,
            "hydra.core.lib.lists.init" => Self::Init,
            "hydra.core.lib.lists.last" => Self::Last,
            "hydra.core.lib.lists.drop" => Self::Drop,
            "hydra.core.lib.lists.foldr" => Self::FoldRight,
            "hydra.core.lib.optionals.bind" => Self::OptBind,
            "hydra.core.lib.optionals.isGiven" => Self::IsGiven,
            "hydra.core.lib.optionals.withDefault" => Self::DefaultValue,
            "hydra.core.lib.lists.find" => Self::Find,
            "hydra.core.lib.lists.isEmpty" => Self::IsEmpty,
            "hydra.core.lib.lists.length" => Self::Length,
            "hydra.core.lib.lists.member" => Self::Member,
            "hydra.core.lib.lists.reverse" => Self::Reverse,
            "hydra.core.lib.strings.toList" => Self::ToList,
            "hydra.core.lib.logic.or" => Self::Or,
            "hydra.core.lib.ordering.lt" => Self::Lt,
            "hydra.core.lib.ordering.gt" => Self::Gt,
            "hydra.core.lib.math.mod" => Self::Mod,
            "hydra.core.lib.math.rem" => Self::Rem,
            "hydra.core.lib.optionals.isNone" => Self::IsNone,
            "hydra.core.lib.optionals.map" => Self::OptMap,
            "hydra.core.lib.optionals.match" => Self::OptMatch,
            "hydra.core.lib.literals.int32ToBigint" => Self::ToBig,
            "hydra.core.lib.literals.bigintToInt64" => Self::ToI64,
            "hydra.core.lib.literals.printInt32" => Self::Print32,
            "hydra.core.lib.literals.printInt64" => Self::Print64,
            "hydra.core.lib.literals.printBigint" => Self::PrintBigint,
            "hydra.core.lib.strings.join" => Self::Join,
            "hydra.core.lib.strings.concat" => Self::Concat,
            "hydra.core.lib.strings.concat2" => Self::Concat2,
            "hydra.core.lib.math.sub" => Self::Sub,
            "hydra.core.lib.pairs.first" => Self::First,
            "hydra.core.lib.eithers.bind" => Self::Bind,
            "hydra.core.lib.eithers.either" => Self::EitherMatch,
            "hydra.core.lib.eithers.mapList" => Self::EitherMapList,
            "hydra.core.lib.maps.keys" => Self::MapKeys,
            "hydra.core.lib.maps.size" => Self::MapSize,
            "hydra.core.lib.maps.delete" => Self::MapDelete,
            "hydra.core.lib.optionals.toList" => Self::OptionalList,
            "hydra.core.lib.eithers.isLeft" => Self::IsLeft,
            "hydra.core.lib.eithers.isRight" => Self::IsRight,
            "hydra.core.lib.strings.isEmpty" => Self::EmptyString,
            "hydra.core.lib.eithers.map" => Self::Map,
            "hydra.core.lib.lists.foldl" => Self::Fold,
            "hydra.core.lib.lists.cons" => Self::Cons,
            "hydra.core.lib.logic.ifElse" => Self::If,
            "hydra.core.lib.logic.and" => Self::And,
            "hydra.core.lib.logic.not" => Self::Not,
            "hydra.core.lib.equality.equal" => Self::Equal,
            "hydra.core.lib.ordering.gte" => Self::Gte,
            "hydra.core.lib.ordering.lte" => Self::Lte,
            "hydra.core.lib.lists.take" => Self::Take,
            _ => return Err(Fault::Unsupported(s.into())),
        })
    }
}

#[derive(Default)]
struct Compiler {
    imports: std::collections::BTreeSet<String>,
    code: Vec<Code>,
    scopes: Vec<Vec<String>>,
}
impl Compiler {
    fn lower(&mut self, e: &Expr, depth: u32) -> Result<Id> {
        if depth == 0 {
            return Err(exhausted(Limit::ExpressionDepth, CALL_DEPTH.into()));
        }
        if self.code.len() > 100_000 {
            return Err(exhausted(Limit::Instructions, 100_000));
        }
        let d = depth - 1;
        let instr = match e {
            Expr::Ref(k) => {
                let binding = self
                    .scopes
                    .iter()
                    .rev()
                    .enumerate()
                    .find_map(|(level, scope)| {
                        scope.iter().position(|s| s == k).map(|slot| (level, slot))
                    });
                match binding {
                    Some((level, slot)) => Code::Slot(level, slot),
                    None => {
                        let op = Primitive::parse(k)?;
                        let (library, _) = k.rsplit_once('.').ok_or(Fault::Pin)?;
                        if !self.imports.contains(library) {
                            return Err(Fault::Pin);
                        }
                        Code::Primitive(op)
                    }
                }
            }
            Expr::Lit(x) => {
                supported(x, MAX_DEPTH)?;
                Code::Literal(x.clone())
            }
            Expr::Lambda(k, x) => {
                self.scopes.push(vec![k.clone()]);
                let body = self.lower(x, d)?;
                self.scopes.pop();
                Code::Lambda(body)
            }
            Expr::Apply(f, x) => {
                let f = self.lower(f, d)?;
                let x = self.lower(x, d)?;
                // Fuse saturated strict primitives into one instruction.
                // Partial, lazy and tail applications retain the ordinary path.
                match self.code[f] {
                    Code::Primitive(op) if op.arity() == 1 => Code::Strict(op, x, None),
                    Code::Apply(g, a)
                        if let Code::Primitive(op) = self.code[g]
                            && op.arity() == 2
                            && !matches!(
                                op,
                                Primitive::And
                                    | Primitive::Or
                                    | Primitive::Bind
                                    | Primitive::OptBind
                                    | Primitive::Add
                                    | Primitive::Sub
                                    | Primitive::Mul
                            ) =>
                    {
                        Code::Strict(op, a, Some(x))
                    }
                    _ => Code::Apply(f, x),
                }
            }
            Expr::Let(bs, x) => {
                self.scopes.push(bs.keys().cloned().collect());
                let defs = bs
                    .values()
                    .map(|b| self.lower(b, d))
                    .collect::<Result<_>>()?;
                let body = self.lower(x, d)?;
                self.scopes.pop();
                Code::Let(defs, body)
            }
            Expr::Pair(a, b) => Code::Pair(self.lower(a, d)?, self.lower(b, d)?),
            Expr::List(xs) => {
                Code::List(xs.iter().map(|x| self.lower(x, d)).collect::<Result<_>>()?)
            }
            Expr::Record(n, fields)
            | Expr::Cases(n, fields)
            | Expr::CasesWithDefault(n, fields, _) => {
                if matches!(e, Expr::Record(..)) {
                    Code::Record(
                        Layout::from_fields(n, fields),
                        fields
                            .values()
                            .map(|v| self.lower(v, d))
                            .collect::<Result<_>>()?,
                    )
                } else {
                    let labels = fields
                        .iter()
                        .map(|(k, v)| Ok((k.clone(), self.lower(v, d)?)))
                        .collect::<Result<_>>()?;
                    let fallback = match e {
                        Expr::CasesWithDefault(_, _, other) => Some(self.lower(other, d)?),
                        _ => None,
                    };
                    Code::Cases(n.clone(), labels, fallback)
                }
            }
            Expr::Project(n, k) => Code::Project(n.clone(), k.clone()),
            Expr::Inject(n, k, x) => Code::Inject(n.clone(), k.clone(), self.lower(x, d)?),
            Expr::Left(x) | Expr::Right(x) => {
                Code::Either(matches!(e, Expr::Right(_)), self.lower(x, d)?)
            }
        };
        let id = self.code.len();
        self.code.push(instr);
        Ok(id)
    }
}
fn supported(x: &Value, depth: u32) -> Result<()> {
    supported_at(x, depth, depth)
}
fn supported_at(x: &Value, depth: u32, maximum: u32) -> Result<()> {
    let supported = |v: &Value, d| supported_at(v, d, maximum);
    if depth == 0 {
        return Err(exhausted(Limit::ValueDepth, maximum.into()));
    }
    match x {
        Value::Optional(_) => Err(Fault::Unsupported("optional".into())),
        Value::Pair(a, b) => {
            supported(a, depth - 1)?;
            supported(b, depth - 1)
        }
        Value::Record(_, m) => m.values().try_for_each(|v| supported(v, depth - 1)),
        Value::List(xs) | Value::Set(xs) => xs.iter().try_for_each(|v| supported(v, depth - 1)),
        Value::Map(xs) => xs.iter().try_for_each(|(k, v)| {
            supported(k, depth - 1)?;
            supported(v, depth - 1)
        }),
        Value::Union(_, _, v) | Value::Left(v) | Value::Right(v) => supported(v, depth - 1),
        _ => Ok(()),
    }
}

pub struct Program {
    // Code indices only have meaning inside this exact prepared program.
    owner: Arc<()>,
    code: Vec<Code>,
    entries: Labels,
    globals: Vec<Id>,
}
/// Pinned adapter data, including native maps. No frame may outlive its invocation.
#[derive(Clone)]
pub struct AdapterState(V);

/// Only local data-plan runners select Table. Wire calls always use Call.
pub enum FoldInput<'a> {
    Call(&'a [Value]),
    Table(&'a [Value]),
}

impl AdapterState {
    /// Cross the value boundary only for a durable snapshot, never per input.
    pub fn snapshot(&self) -> Result<Value> {
        Machine::boundary(&mut Usage::default()).output(&self.0, MAX_DEPTH)
    }

    pub fn restore(value: &Value) -> Result<Self> {
        supported(value, MAX_DEPTH)?;
        if !value.valid() {
            return Err(Fault::Type);
        }
        Machine::boundary(&mut Usage::default())
            .input(value)
            .map(Self)
    }
}

impl Program {
    pub fn prepare(bundle: &Bundle, expected: &str) -> Result<Self> {
        bundle.verify(expected).map_err(|_| Fault::Pin)?;
        if bundle.kernel != "0.18.2"
            || bundle.primitives != MATH
            || bundle
                .imports
                .iter()
                .any(|(name, digest)| library(name) != Some(digest.as_str()))
        {
            return Err(Fault::Pin);
        }
        let mut compiler = Compiler {
            imports: bundle.imports.keys().cloned().collect(),
            ..Default::default()
        };
        compiler.scopes.push(bundle.terms.keys().cloned().collect());
        let mut entries = Labels::new();
        let mut globals = Vec::new();
        for (k, v) in &bundle.terms {
            if k.starts_with("hydra.core.lib.") {
                return Err(Fault::Unsupported(k.clone()));
            }
            entries.insert(k.clone(), globals.len());
            // Nested calls and lambdas can be deeper than the values they
            // produce. Literal and runtime data still have a separate limit.
            globals.push(compiler.lower(&v.body, CALL_DEPTH)?);
        }
        Ok(Self {
            owner: Arc::new(()),
            code: compiler.code,
            entries,
            globals,
        })
    }
    /// Resolve a batch of globals to code IDs. Slots follow the supplied order.
    pub fn scalar_slots<'a>(
        &self,
        names: impl IntoIterator<Item = (&'a str, u64)>,
    ) -> Result<ScalarSlots> {
        let mut slots = ScalarSlots {
            owner: Arc::clone(&self.owner),
            by_code: BTreeMap::new(),
        };
        for (index, (name, cost)) in names.into_iter().enumerate() {
            let id = self.globals[*self.entries.get(name).ok_or(Fault::Pin)?];
            if slots.by_code.insert(id, (index, cost)).is_some() {
                return Err(Fault::Pin);
            }
        }
        Ok(slots)
    }

    pub fn run(&self, name: &str, args: &[Value], fuel: u64) -> Result<Value> {
        self.run_with_scalar(name, args, fuel, None)
    }

    /// One local batch invocation. Ordinary calls and broker folds keep their
    /// own budgets. Validate the entire nested text table before granting room.
    pub fn run_tables(
        &self,
        name: &str,
        prefix: &[Value],
        tables: &Value,
        scalar: Option<ScalarKernel<'_, &str>>,
    ) -> Result<Value> {
        self.run_tables_with_kernels(name, prefix, tables, scalar.map(Kernels::Single))
    }

    pub fn run_tables_with_kernels(
        &self,
        name: &str,
        prefix: &[Value],
        tables: &Value,
        scalar: Option<Kernels<'_, &str>>,
    ) -> Result<Value> {
        let Value::List(inputs) = tables else {
            return Err(Fault::Type);
        };
        let mut count = 0usize;
        for input in inputs {
            let Value::List(rows) = input else {
                return Err(Fault::Type);
            };
            for row in rows {
                let Value::List(cells) = row else {
                    return Err(Fault::Type);
                };
                if !cells.iter().all(|v| matches!(v, Value::Text(_))) {
                    return Err(Fault::Type);
                }
            }
            count = count.saturating_add(rows.len());
        }
        self.run_batch(name, prefix, tables, count, scalar)
    }

    /// Local record of typed lists. Each invocation borrows the snapshot and
    /// pays the same bounded cost per row as a local text table.
    pub fn run_snapshot(&self, name: &str, prefix: &[Value], snapshot: &Value) -> Result<Value> {
        let Value::Record(_, fields) = snapshot else {
            return Err(Fault::Type);
        };
        let mut count = 0usize;
        for field in fields.values() {
            let Value::List(rows) = field else {
                return Err(Fault::Type);
            };
            count = count.saturating_add(rows.len());
        }
        supported(snapshot, MAX_DEPTH)?;
        if !snapshot.valid() {
            return Err(Fault::Type);
        }
        self.run_batch(name, prefix, snapshot, count, None)
    }

    fn run_batch(
        &self,
        name: &str,
        prefix: &[Value],
        tables: &Value,
        count: usize,
        scalar: Option<Kernels<'_, &str>>,
    ) -> Result<Value> {
        let mut usage = Usage::default();
        let out = self.invoke(name, prefix, MAX_FUEL, scalar, &mut usage, |rt, f| {
            rt.table_budget(count, 32);
            let input = rt.input(tables)?;
            let result = rt.apply(f, input, rt.call_depth)?;
            rt.output(&result, MAX_DEPTH)
        });
        if matches!(out, Err(Fault::Limit)) {
            eprintln!("{name} batch of {count} rows: {usage:?}");
        }
        out
    }

    /// Install a scalar implementation for one global in this invocation only.
    pub fn run_with_scalar(
        &self,
        name: &str,
        args: &[Value],
        fuel: u64,
        scalar: Option<ScalarKernel<'_, &str>>,
    ) -> Result<Value> {
        self.run_with_kernels(name, args, fuel, scalar.map(Kernels::Single))
    }

    pub fn run_with_kernels(
        &self,
        name: &str,
        args: &[Value],
        fuel: u64,
        scalar: Option<Kernels<'_, &str>>,
    ) -> Result<Value> {
        self.evaluate(name, args, fuel, scalar, &mut Usage::default())
    }

    /// Compare a Hydra test's (actual, expected) while both values still belong
    /// to this invocation. Native maps never need a wire representation.
    pub fn check_pair(&self, name: &str, scalar: Option<ScalarKernel<'_, &str>>) -> Result<bool> {
        self.measured_pair(name, scalar).0
    }

    /// Require both pairs to agree internally and across engines. Keep the
    /// reference data by shared handle so repeated subtrees stay shared.
    pub fn compare_pair(&self, name: &str, scalar: Option<ScalarKernel<'_, &str>>) -> Result<bool> {
        self.compare_pair_with_kernels(name, scalar.map(Kernels::Single))
    }

    pub fn compare_pair_with_kernels(
        &self,
        name: &str,
        scalar: Option<Kernels<'_, &str>>,
    ) -> Result<bool> {
        let reference = self.invoke(
            name,
            &[],
            MAX_FUEL,
            None,
            &mut Usage::default(),
            |rt, pair| {
                let Item::Pair(actual, expected) = &*pair else {
                    return Err(Fault::Type);
                };
                Ok(rt
                    .equal(actual, expected, MAX_DEPTH)?
                    .then(|| actual.clone()))
            },
        )?;
        let Some(reference) = reference else {
            return Ok(false);
        };
        self.invoke(
            name,
            &[],
            MAX_FUEL,
            scalar,
            &mut Usage::default(),
            |rt, pair| {
                let Item::Pair(actual, expected) = &*pair else {
                    return Err(Fault::Type);
                };
                Ok(rt.equal(actual, expected, MAX_DEPTH)?
                    && rt.equal(actual, &reference, MAX_DEPTH)?)
            },
        )
    }
    pub fn measured_pair(
        &self,
        name: &str,
        scalar: Option<ScalarKernel<'_, &str>>,
    ) -> (Result<bool>, Usage) {
        self.measured_pair_with_kernels(name, scalar.map(Kernels::Single))
    }

    pub fn measured_pair_with_kernels(
        &self,
        name: &str,
        scalar: Option<Kernels<'_, &str>>,
    ) -> (Result<bool>, Usage) {
        let mut usage = Usage::default();
        let answer = self.invoke(name, &[], MAX_FUEL, scalar, &mut usage, |rt, value| {
            let Item::Pair(actual, expected) = &*value else {
                return Err(Fault::Type);
            };
            rt.equal(actual, expected, MAX_DEPTH)
        });
        if matches!(answer, Err(Fault::Limit)) && usage.limit.is_none() {
            usage.limit = Some(Limit::Depth);
        }
        (answer, usage)
    }

    /// Evaluate a compiler pass over local syntax trees on the loader stack.
    /// This path never decodes wire messages or invokes native callbacks.
    pub fn compiler_pass(&self, name: &str, args: &[Value]) -> (Result<Value>, Usage) {
        const TREE: u32 = 384;
        let _guard = RestoreDepth(NODE_DEPTH.replace(TREE));
        let mut usage = Usage::default();
        let result = self.invoke(name, &[], MAX_FUEL, None, &mut usage, |rt, mut f| {
            for x in args {
                supported(x, TREE)?;
                if !x.valid() {
                    return Err(Fault::Type);
                }
                let arg = rt.input(x)?;
                f = rt.apply(f, arg, LOADER_DEPTH)?;
            }
            rt.output(&f, TREE)
        });
        (result, usage)
    }
    pub fn measured(&self, name: &str, args: &[Value], fuel: u64) -> (Result<Value>, Usage) {
        let mut usage = Usage::default();
        let answer = self.evaluate(name, args, fuel, None, &mut usage);
        if matches!(answer, Err(Fault::Limit)) && usage.limit.is_none() {
            usage.limit = Some(Limit::Depth);
        }
        (answer, usage)
    }

    fn evaluate(
        &self,
        name: &str,
        args: &[Value],
        fuel: u64,
        scalar: Option<Kernels<'_, &str>>,
        usage: &mut Usage,
    ) -> Result<Value> {
        self.invoke(name, args, fuel, scalar, usage, |rt, value| {
            rt.output(&value, MAX_DEPTH)
        })
    }

    pub fn adapter_start(&self, name: &str) -> Result<AdapterState> {
        self.invoke(name, &[], MAX_FUEL, None, &mut Usage::default(), |_, v| {
            if v.0.keep != 0 {
                return Err(Fault::Type);
            }
            Ok(AdapterState(v))
        })
    }

    /// An immutable state argument stays inside the evaluator, including maps.
    pub fn state_query(
        &self,
        name: &str,
        state: &AdapterState,
        args: &[Value],
        scalar: Option<ScalarKernel<'_, &str>>,
    ) -> Result<Value> {
        self.state_query_with_kernels(name, state, args, scalar.map(Kernels::Single))
    }

    pub fn state_query_with_kernels(
        &self,
        name: &str,
        state: &AdapterState,
        args: &[Value],
        scalar: Option<Kernels<'_, &str>>,
    ) -> Result<Value> {
        self.invoke(
            name,
            &[],
            MAX_FUEL,
            scalar,
            &mut Usage::default(),
            |rt, f| {
                let value = rt.with_state(f, &state.0, args)?;
                rt.output(&value, MAX_DEPTH)
            },
        )
    }

    /// Evaluate a checked fold without publishing the proposed state. A caller
    /// can discard it if the durable append fails.
    pub fn state_fold(
        &self,
        name: &str,
        prefix: &[Value],
        state: &AdapterState,
        args: &[Value],
    ) -> Result<AdapterState> {
        self.try_fold(name, prefix, state, args, None)?
            .map_err(|_| Fault::Type)
    }

    /// The outer result reports evaluation faults. A Hydra Left is data.
    pub fn try_fold(
        &self,
        name: &str,
        prefix: &[Value],
        state: &AdapterState,
        args: &[Value],
        scalar: Option<ScalarKernel<'_, &str>>,
    ) -> Result<std::result::Result<AdapterState, Value>> {
        self.measured_fold(
            name,
            prefix,
            state,
            FoldInput::Call(args),
            scalar,
            &mut Usage::default(),
        )
    }
    pub fn measured_fold(
        &self,
        name: &str,
        prefix: &[Value],
        state: &AdapterState,
        input: FoldInput<'_>,
        scalar: Option<ScalarKernel<'_, &str>>,
        usage: &mut Usage,
    ) -> Result<std::result::Result<AdapterState, Value>> {
        self.measured_fold_with_kernels(
            name,
            prefix,
            state,
            input,
            scalar.map(Kernels::Single),
            usage,
        )
    }

    pub fn measured_fold_with_kernels(
        &self,
        name: &str,
        prefix: &[Value],
        state: &AdapterState,
        input: FoldInput<'_>,
        scalar: Option<Kernels<'_, &str>>,
        usage: &mut Usage,
    ) -> Result<std::result::Result<AdapterState, Value>> {
        *usage = Usage::default();
        self.invoke(name, prefix, MAX_FUEL, scalar, usage, |rt, f| {
            let args = match input {
                FoldInput::Call(args) => args,
                FoldInput::Table(args) => {
                    let Some(Value::List(rows)) = args.last() else {
                        return Err(Fault::Type);
                    };
                    if !rows.iter().all(|row| matches!(row, Value::List(_))) {
                        return Err(Fault::Type);
                    }
                    // One allowance per 512 rows including the header. Never
                    // replenish mid-fold, even when a table exceeds 2048 rows.
                    rt.table_budget(rows.len(), 4);
                    args
                }
            };
            let value = rt.with_state(f, &state.0, args)?;
            match &*value {
                Item::Either(true, next) if next.0.keep == 0 => Ok(Ok(AdapterState(next.clone()))),
                Item::Either(false, reason) => Ok(Err(rt.output(reason, MAX_DEPTH)?)),
                _ => Err(Fault::Type),
            }
        })
    }

    /// Keep the next state only after the complete reply crosses the data boundary.
    pub fn adapter_step(
        &self,
        name: &str,
        state: &mut AdapterState,
        args: &[Value],
    ) -> Result<Value> {
        self.invoke(name, &[], MAX_FUEL, None, &mut Usage::default(), |rt, f| {
            let value = rt.with_state(f, &state.0, args)?;
            match &*value {
                Item::Either(false, _) => rt.output(&value, MAX_DEPTH),
                Item::Either(true, pair) => {
                    let Item::Pair(next, reply) = &**pair else {
                        return Err(Fault::Type);
                    };
                    if next.0.keep != 0 {
                        return Err(Fault::Type);
                    }
                    let output = rt.output(reply, MAX_DEPTH)?;
                    state.0 = next.clone();
                    Ok(Value::Right(Box::new(output)))
                }
                _ => Err(Fault::Type),
            }
        })
    }

    fn invoke<T>(
        &self,
        name: &str,
        args: &[Value],
        fuel: u64,
        scalar: Option<Kernels<'_, &str>>,
        usage: &mut Usage,
        finish: impl FnOnce(&mut Machine<'_>, V) -> Result<T>,
    ) -> Result<T> {
        if fuel == 0 || fuel > MAX_FUEL {
            usage.limit = Some(Limit::Fuel);
            return Err(exhausted(Limit::Fuel, MAX_FUEL));
        }
        if args.len() > MAX_CALLS {
            usage.limit = Some(Limit::Arguments);
            return Err(exhausted(Limit::Arguments, MAX_CALLS as u64));
        }
        let slot = *self
            .entries
            .get(name)
            .ok_or_else(|| Fault::Unsupported(name.into()))?;
        for x in args {
            supported(x, MAX_DEPTH)?;
            if !x.valid() {
                return Err(Fault::Type);
            }
        }
        let scalar = match scalar {
            Some(Kernels::Single((key, cost, f))) => {
                let slot = *self.entries.get(key).ok_or(Fault::Pin)?;
                Some(Kernels::Single((self.globals[slot], cost, f)))
            }
            Some(Kernels::Batch(slots, f)) => {
                if !Arc::ptr_eq(&self.owner, &slots.owner) {
                    return Err(Fault::Pin);
                }
                Some(Kernels::Batch(slots, f))
            }
            None => None,
        };
        let mut rt = Machine {
            scalar,
            code: &self.code,
            frames: vec![Frame::scope(0, &self.globals)],
            pinned: 1,
            fuel,
            fuel_limit: fuel,
            ..Machine::boundary(usage)
        };
        let answer = (|| {
            // A nullary compiler pass can do all its work while forcing the
            // entry. Apply the local AST budget before forcing it, once.
            let depth = if NODE_DEPTH.get() > MAX_DEPTH {
                rt.table_budget(512 * 32, 32);
                LOADER_DEPTH
            } else { rt.call_depth };
            let mut result = rt.force(0, slot, depth)?;
            for x in args {
                let arg = rt.input(x)?;
                result = rt.apply(result, arg, rt.call_depth)?
            }
            finish(&mut rt, result)
        })();
        rt.usage.fuel_used = rt.fuel_limit - rt.fuel;
        if let Err(Fault::LimitExceeded(kind, _)) = &answer {
            rt.usage.limit = Some(*kind);
        }
        answer
    }
}

/// A suspended computation. Only data crosses the boundary. The caller owns
/// dispatch and must consume this invocation to apply its continuation.
pub struct Suspension<'a> {
    rt: Machine<'a>,
    value: V,
    next: Option<V>,
    previous_table: Option<V>,
}

impl Program {
    /// Opt in only on a dedicated large-stack loader thread. This does
    /// not grant additional fuel, value depth or space to ordinary calls.
    pub fn with_local_calls<T>(f: impl FnOnce() -> T) -> T {
        let _restore = RestoreCalls(LOCAL_CALLS.replace(true));
        f()
    }
    /// Local compilation may carry whole syntax trees across a suspension.
    /// Restore wire limits even if the compiler exits early.
    pub fn with_compiler_budget<T>(f:impl FnOnce()->T)->T{
        let _guard=RestoreDepth(NODE_DEPTH.replace(384));
        f()
    }
    pub fn suspend<'a>(&'a self, name: &str, usage: &'a mut Usage) -> Result<Suspension<'a>> {
        let slot = *self
            .entries
            .get(name)
            .ok_or_else(|| Fault::Unsupported(name.into()))?;
        let mut rt = Machine {
            code: &self.code,
            frames: vec![Frame::scope(0, &self.globals)],
            pinned: 1,
            ..Machine::boundary(usage)
        };
        if NODE_DEPTH.get()>MAX_DEPTH { rt.table_budget(512 * 32, 32); }
        let value = rt.force(0, slot, rt.call_depth)?;
        Ok(Suspension {
            rt,
            value,
            next: None,
            previous_table: None,
        })
    }
}
impl<'a> Suspension<'a> {
    /// Cumulative usage and the current fuel and byte ceilings.
    pub fn usage(&self) -> (&Usage, u64, usize) {
        (self.rt.usage, self.rt.fuel_limit, (1 + self.rt.extra) * MAX_BYTES)
    }
    pub fn variant(&self) -> Result<(&str, &str)> {
        let Item::Union(n, k, _) = &*self.value else {
            return Err(Fault::Type);
        };
        Ok((n, k))
    }
    pub fn finish(&mut self, ty: &str, tag: &str) -> Result<Value> {
        let Item::Union(n, k, v) = &*self.value else {
            return Err(Fault::Type);
        };
        if n != ty || k != tag {
            return Err(Fault::Type);
        }
        self.rt.output(v, NODE_DEPTH.get())
    }
    pub fn request(
        &mut self,
        continuation: &str,
    ) -> Result<(String, String, BTreeMap<String, Value>)> {
        let Item::Union(n, k, v) = &*self.value else {
            return Err(Fault::Type);
        };
        let Item::Record(layout, values) = &**v else {
            return Err(Fault::Type);
        };
        let mut fields = BTreeMap::new();
        for (key, x) in layout.fields.iter().zip(values) {
            if key == continuation {
                if !matches!(&**x, Item::Function(..) | Item::Partial(..)) {
                    return Err(Fault::Type);
                }
                self.next = Some(x.clone());
            } else {
                fields.insert(key.clone(), self.rt.output(x, NODE_DEPTH.get())?);
            }
        }
        if self.next.is_none() {
            return Err(Fault::Type);
        }
        Ok((n.clone(), k.clone(), fields))
    }
    pub fn resume(mut self, answer: &Value) -> Result<Self> {
        let f = self.next.take().ok_or(Fault::Type)?;
        supported(answer, NODE_DEPTH.get())?;
        if !answer.valid() {
            return Err(Fault::Type);
        }
        if let Value::Record(_, fields) = answer {
            let rows = fields
                .values()
                .filter_map(|x| {
                    if let Value::List(xs) = x {
                        Some(xs.len())
                    } else {
                        None
                    }
                })
                .sum::<usize>();
            self.rt.table_budget(rows, 32);
        }
        // Only the local compiler passes entire versions of tables through
        // multiple effects. Keep one charged input within this invocation.
        // Small unrelated replies do not evict it. No cross-request cache.
        let table = NODE_DEPTH.get() > MAX_DEPTH
            && matches!(answer, Value::Record(_, fields) if !fields.is_empty()
                && fields.values().all(|v| matches!(v, Value::Map(_))));
        let x = if table {
            let x = self.rt.input_with_previous(answer, self.previous_table.as_ref())?;
            self.previous_table = Some(x.clone());
            x
        } else {
            self.rt.input(answer)?
        };
        self.value = self.rt.apply(f, x, self.rt.call_depth)?;
        Ok(self)
    }
}

// Runtime closures contain frame indices only. Each invocation owns every
// frame, including recursive thunks. No Rc edge can point back to a frame.
// Track the highest frame referenced by any child without walking the
// accumulator on each step. Limit nesting when constructing the value,
// including intermediate values that never reach the output boundary.
#[derive(Clone)]
struct V(Rc<Node>);
struct Node {
    item: Item,
    keep: usize,
    depth: u32,
    credit: Option<Credit>,
}
// Values may be shared by frame slots, collections and the caller. Return
// the storage charge to its originating invocation only on the last drop.
struct Credit(Rc<std::cell::Cell<usize>>, usize);
impl Drop for Credit {
    fn drop(&mut self) {
        self.0.set(self.0.get() + self.1);
    }
}
impl std::ops::Deref for V {
    type Target = Item;
    fn deref(&self) -> &Item {
        &self.0.item
    }
}
impl V {
    // Exact comparison with an already validated input. Count every node
    // as input() would. Compare nested keys in validated order, including
    // their types. Never reuse on a key or pointer match alone.
    fn matches_input(&self, x: &Value, nodes: &mut u64) -> bool {
        *nodes += 1;
        match (&**self, x) {
            (Item::Scalar(a), b) => a == b,
            (Item::Index(xs), Value::Map(ys)) => xs.len() == ys.len()
                && xs.iter().zip(ys).all(|((k, a), (j, b))| {
                    k.value().is_ok_and(|key| key.matches_input(j, nodes))
                        && a.matches_input(b, nodes)
                }),
            (Item::Set(xs), Value::Set(ys)) => xs.len() == ys.len()
                && xs.values().zip(ys).all(|(a, b)| a.matches_input(b, nodes)),
            (Item::Pair(a, b), Value::Pair(c, d)) => {
                a.matches_input(c, nodes) && b.matches_input(d, nodes)
            }
            (Item::List(xs), Value::List(ys)) => xs.len() == ys.len()
                && xs.iter().zip(ys).all(|(a, b)| a.matches_input(b, nodes)),
            (Item::Record(layout, xs), Value::Record(name, ys)) => {
                layout.name == *name && layout.fields.iter().eq(ys.keys())
                    && xs.iter().zip(ys.values()).all(|(a, b)| a.matches_input(b, nodes))
            }
            (Item::Union(n, k, v), Value::Union(m, j, w)) => {
                n == m && k == j && v.matches_input(w, nodes)
            }
            (Item::Either(false, a), Value::Left(b)) | (Item::Either(true, a), Value::Right(b)) => {
                a.matches_input(b, nodes)
            }
            _ => false,
        }
    }

    fn new(item: Item) -> Result<Self> {
        let mut keep = 0;
        let mut depth = 1;
        let mut see = |v: &V| {
            keep = keep.max(v.0.keep);
            depth = depth.max(1 + v.0.depth);
        };
        match &item {
            Item::Function(_, env) | Item::Deferred(_, env) => keep = env + 1,
            Item::Pair(a, b) => {
                see(a);
                see(b)
            }
            Item::Partial(_, xs) | Item::List(xs) => xs.iter().for_each(see),
            Item::Index(index) | Item::Set(index) => index.values().for_each(see),
            Item::Record(_, m) => m.iter().for_each(see),
            Item::Union(_, _, v) | Item::Either(_, v) => see(v),
            Item::Scalar(_) => {}
        }
        if depth > NODE_DEPTH.get() {
            return Err(exhausted(Limit::ValueDepth, NODE_DEPTH.get().into()));
        }
        Ok(Self(Rc::new(Node {
            item,
            keep,
            depth,
            credit: None,
        })))
    }
}
enum Item {
    Set(BTreeMap<Key, V>),
    Index(BTreeMap<Key, V>),
    Scalar(Value),
    Pair(V, V),
    List(Vec<V>),
    Record(Arc<Layout>, Box<[V]>),
    Union(String, String, V),
    Either(bool, V),
    Function(Id, Id),
    Partial(Primitive, Vec<V>),
    Deferred(Id, Id),
}
fn boolean(b: bool) -> Result<V> {
    V::new(Item::Scalar(Value::Bool(b)))
}
#[derive(Clone, PartialOrd, Ord, PartialEq, Eq)]
enum Key {
    Unit,
    List(Vec<Key>),
    Optional(Option<Box<Key>>),
    Union(String, String, Box<Key>),
    Record(String, BTreeMap<String, Key>),
    Text(String),
    Bool(bool),
    I32(i32),
    I64(i64),
    Float(Float64),
    Pair(Box<Key>, Box<Key>),
}
impl Key {
    fn value(&self) -> Result<V> {
        V::new(match self {
            Self::Unit => Item::Scalar(Value::Unit),
            Self::List(xs) => Item::List(xs.iter().map(Key::value).collect::<Result<_>>()?),
            Self::Optional(x) => return optional(x.as_ref().map(|k| k.value()).transpose()?),
            Self::Union(n, k, x) => Item::Union(n.clone(), k.clone(), x.value()?),
            Self::Record(n, fs) => Item::Record(
                Layout::from_fields(n, fs),
                fs.values().map(Key::value).collect::<Result<_>>()?,
            ),
            Self::Text(s) => Item::Scalar(Value::Text(s.clone())),
            Self::Bool(b) => Item::Scalar(Value::Bool(*b)),
            Self::I32(n) => Item::Scalar(Value::Int32(*n)),
            Self::I64(n) => Item::Scalar(Value::Int64(n.to_string())),
            Self::Float(n) => Item::Scalar(Value::Float64(*n)),
            Self::Pair(x, y) => Item::Pair(x.value()?, y.value()?),
        })
    }
    fn cost(&self) -> usize {
        96 + match self {
            Self::List(xs) => xs.iter().map(Key::cost).sum(),
            Self::Optional(Some(x)) => x.cost(),
            Self::Union(n, k, x) => n.len() + k.len() + x.cost(),
            Self::Record(n, fs) => {
                n.len() + fs.iter().map(|(k, v)| k.len() + v.cost()).sum::<usize>()
            }
            Self::Text(s) => s.len(),
            Self::Pair(x, y) => x.cost() + y.cost(),
            _ => 0,
        }
    }
}
impl Machine<'_> {
    fn with_state(&mut self, f: V, state: &V, args: &[Value]) -> Result<V> {
        if args.len() >= MAX_CALLS {
            self.usage.limit = Some(Limit::Arguments);
            return Err(exhausted(Limit::Arguments, (MAX_CALLS - 1) as u64));
        }
        if state.0.keep != 0 {
            return Err(Fault::Limit);
        }
        let mut value = self.apply(f, state.clone(), self.call_depth)?;
        for x in args {
            supported(x, MAX_DEPTH)?;
            if !x.valid() {
                return Err(Fault::Type);
            }
            let arg = self.input(x)?;
            value = self.apply(value, arg, self.call_depth)?;
        }
        Ok(value)
    }
    fn charged_key(&mut self, x: &V) -> Result<(Key, usize)> {
        self.room += self.returned.take();
        let before = self.room;
        let key = self.key(x)?;
        Ok((key, before - self.room))
    }
    fn compare_keys(&mut self, a: &V, b: &V) -> Result<std::cmp::Ordering> {
        // The wire contract admits canonical signed decimal strings only.
        // Compare magnitudes by digit count and then lexically.
        if let (Item::Scalar(Value::Bigint(x)), Item::Scalar(Value::Bigint(y))) = (&**a, &**b) {
            let order = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
            return Ok(match (x.starts_with('-'), y.starts_with('-')) {
                (true, false) => std::cmp::Ordering::Less,
                (false, true) => std::cmp::Ordering::Greater,
                (true, true) => order.reverse(),
                (false, false) => order,
            });
        }
        self.room += self.returned.take();
        let before = self.room;
        let order = self.key(a)?.cmp(&self.key(b)?);
        self.room = before;
        Ok(order)
    }
    fn key(&mut self, x: &V) -> Result<Key> {
        self.charge(64)?;
        Ok(match &**x {
            Item::Scalar(Value::Unit) => Key::Unit,
            Item::List(xs) => {
                self.charge(xs.len() * std::mem::size_of::<Key>())?;
                Key::List(xs.iter().map(|v| self.key(v)).collect::<Result<_>>()?)
            }
            Item::Union(n, _, _) if n == "hydra.optional" => Key::Optional(
                as_optional(x)?
                    .map(|v| self.key(v).map(Box::new))
                    .transpose()?,
            ),
            Item::Union(n, k, v) => {
                self.charge(n.len() + k.len())?;
                Key::Union(n.clone(), k.clone(), Box::new(self.key(v)?))
            }
            Item::Record(layout, fs) => {
                self.charge(layout.name.len() + fs.len() * 96)?;
                let mut fields = BTreeMap::new();
                for (k, v) in layout.fields.iter().zip(fs) {
                    self.charge(k.len())?;
                    fields.insert(k.clone(), self.key(v)?);
                }
                Key::Record(layout.name.clone(), fields)
            }
            Item::Scalar(Value::Text(t)) => {
                self.charge(t.len())?;
                Key::Text(t.clone())
            }
            Item::Scalar(Value::Bool(v)) => Key::Bool(*v),
            Item::Scalar(Value::Int32(v)) => Key::I32(*v),
            Item::Scalar(Value::Int64(v)) => Key::I64(v.parse().map_err(|_| Fault::Type)?),
            Item::Scalar(Value::Float64(v)) => Key::Float(*v),
            Item::Pair(l, r) => Key::Pair(Box::new(self.key(l)?), Box::new(self.key(r)?)),
            _ => return Err(Fault::Unsupported("key type".into())),
        })
    }
}
fn as_optional(v: &V) -> Result<Option<&V>> {
    match &**v {
        Item::Union(n, k, x) if n == "hydra.optional" && k == "given" => Ok(Some(x)),
        Item::Union(n, k, x)
            if n == "hydra.optional"
                && k == "none"
                && matches!(&**x, Item::Scalar(Value::Unit)) =>
        {
            Ok(None)
        }
        _ => Err(Fault::Type),
    }
}
fn optional(v: Option<V>) -> Result<V> {
    let (tag, item) = match v {
        Some(x) => ("given", x),
        None => ("none", V::new(Item::Scalar(Value::Unit))?),
    };
    V::new(Item::Union("hydra.optional".into(), tag.into(), item))
}
enum Binding {
    Pending(Id),
    Evaluating,
    Ready(V),
}
struct Frame {
    parent: Id,
    slots: Vec<Binding>,
}
impl Frame {
    fn scope(parent: Id, defs: &[Id]) -> Self {
        Self {
            parent,
            slots: defs.iter().copied().map(Binding::Pending).collect(),
        }
    }
}
#[cfg(test)]
#[test]
fn distinct_keeps_first_occurrence_of_structural_values() {
    let mut usage = Usage::default();
    let mut rt = Machine::boundary(&mut usage);
    let record = |n| Value::Record("Definition".into(), BTreeMap::from([
        ("annotations".into(), Value::Map(vec![(
            Value::Text("tags".into()), Value::Set(vec![Value::Int32(n)])
        )])),
    ]));
    let values = Value::List(vec![record(2), record(1), record(2), record(3), record(1)]);
    let xs = rt.input(&values).unwrap();
    let result = rt.primitive(Primitive::Distinct, &[xs], MAX_DEPTH).unwrap();
    assert_eq!(rt.output(&result, MAX_DEPTH).unwrap(),
               Value::List(vec![record(2), record(1), record(3)]));
}

#[cfg(test)]
#[test]
fn shared_inputs_keep_only_equal_rows_and_charge_fuel() {
    let mut usage = Usage::default();
    let mut rt = Machine::boundary(&mut usage);
    let row = |n| Value::Record("Row".into(), BTreeMap::from([
        ("constraints".into(), Value::Map(vec![(
            Value::Text("name".into()), Value::Set(vec![Value::Int32(2)])
        )])),
        ("data".into(), Value::List(vec![Value::Int32(n)])),
    ]));
    let rows = |entries: &[(i32, i32)]| Value::Map(entries.iter()
        .map(|&(k, n)| (Value::Int32(k), row(n))).collect());
    let old = rt.input(&rows(&[(1, 10), (2, 20), (3, 30)])).unwrap();
    let new = rows(&[(2, 20), (3, 31), (4, 40)]);
    let start = rt.fuel;
    let v = rt.input_with_previous(&new, Some(&old)).unwrap();
    let cost = start - rt.fuel;
    let start = rt.fuel;
    rt.input(&new).unwrap();
    assert_eq!(cost, start - rt.fuel);
    assert_eq!(rt.output(&v, MAX_DEPTH).unwrap(), new);
    let (Item::Index(a), Item::Index(b)) = (&*old, &*v) else { panic!() };
    assert!(Rc::ptr_eq(&a.values().nth(1).unwrap().0, &b.values().next().unwrap().0));
    let duplicate = rows(&[(2, 20), (2, 20)]);
    assert!(matches!(rt.input_with_previous(&duplicate, Some(&v)), Err(Fault::Type)));
    let mut malformed = rows(&[(2, 20)]);
    let Value::Map(entries) = &mut malformed else { panic!() };
    let Value::Record(_, fields) = &mut entries[0].1 else { panic!() };
    fields.insert("constraints".into(), Value::Set(vec![Value::Int32(2), Value::Int32(1)]));
    assert!(matches!(rt.input_with_previous(&malformed, Some(&v)), Err(Fault::Type)));
}

struct Machine<'a> {
    scalar: Option<Kernels<'a, Id>>,
    code: &'a [Code],
    frames: Vec<Frame>,
    pinned: usize,
    returned: Rc<std::cell::Cell<usize>>,
    memo: BTreeMap<Id, BTreeMap<String, V>>,
    memo_bytes: usize,
    fuel: u64,
    fuel_limit: u64,
    call_depth: u32,
    stack_origin: usize,
    room: usize,
    extra: usize,
    usage: &'a mut Usage,
}
impl<'a> Machine<'a> {
    fn boundary(usage: &'a mut Usage) -> Self {
        Self {
            scalar: None,
            code: &[],
            frames: Vec::new(),
            pinned: 0,
            returned: Rc::default(),
            memo: BTreeMap::new(),
            memo_bytes: 0,
            fuel: MAX_FUEL,
            fuel_limit: MAX_FUEL,
            call_depth: if LOCAL_CALLS.get() { LOADER_DEPTH } else { CALL_DEPTH },
            stack_origin: std::ptr::addr_of!(usage) as usize,
            room: MAX_BYTES,
            extra: 0,
            usage,
        }
    }
}
impl Machine<'_> {
    fn table_budget(&mut self, rows: usize, maximum: usize) {
        let extra = rows.div_ceil(512).clamp(1, maximum) - 1;
        let delta = extra.saturating_sub(self.extra);
        self.extra += delta;
        self.room += delta * MAX_BYTES;
        self.fuel += delta as u64 * MAX_FUEL;
        self.fuel_limit += delta as u64 * MAX_FUEL;
    }

    fn charge(&mut self, n: usize) -> Result<()> {
        self.room += self.returned.take();
        let needed = ((1 + self.extra) * MAX_BYTES - self.room).saturating_add(n);
        self.usage.peak_bytes = self.usage.peak_bytes.max(needed);
        self.room = self.room.checked_sub(n).ok_or_else(|| {
            self.usage.limit = Some(Limit::Space);
            exhausted(Limit::Space, ((1 + self.extra) * MAX_BYTES) as u64)
        })?;
        Ok(())
    }
    fn spend(&mut self, cost: u64) -> Result<()> {
        self.fuel = self.fuel.checked_sub(cost).ok_or_else(|| {
            self.usage.limit = Some(Limit::Fuel);
            exhausted(Limit::Fuel, self.fuel_limit)
        })?;
        self.usage.fuel_used = self.fuel_limit - self.fuel;
        Ok(())
    }
    fn tick(&mut self, d: u32) -> Result<u32> {
        self.spend(1)?;
        let depth = self.call_depth.saturating_sub(d) + 1;
        if depth > self.usage.peak_calls && d != 0 {
            self.usage.peak_calls = depth;
            let span = (std::ptr::addr_of!(d) as usize).abs_diff(self.stack_origin);
            self.usage.peak_stack_span = self.usage.peak_stack_span.max(span);
        }
        d.checked_sub(1).ok_or_else(|| {
            self.usage.limit = Some(Limit::Depth);
            exhausted(Limit::Depth, self.call_depth.into())
        })
    }
    fn force(&mut self, env: Id, slot: usize, d: u32) -> Result<V> {
        let id = match &self.frames[env].slots[slot] {
            Binding::Ready(x) => return Ok(x.clone()),
            Binding::Evaluating => return Err(Fault::Cycle),
            Binding::Pending(id) => *id,
        };
        self.frames[env].slots[slot] = Binding::Evaluating;
        let x = self.eval(id, env, d)?;
        // A previously pending binding in an outer scope may have captured
        // a frame allocated inside the fold. Keep that prefix as well.
        if x.0.keep > env + 1 {
            self.pinned = self.pinned.max(x.0.keep);
        }
        self.frames[env].slots[slot] = Binding::Ready(x.clone());
        Ok(x)
    }
    fn equal(&mut self, a: &V, b: &V, depth: u32) -> Result<bool> {
        if let (Item::Scalar(x), Item::Scalar(y)) = (&**a, &**b) {
            self.tick(depth)?;
            self.tick(depth)?;
            return Ok(x == y);
        }
        // Retain the comparison budget even though neither value is copied.
        self.room += self.returned.take();
        let before = self.room;
        let result = self.same_data(a, b, depth);
        self.room = before;
        result
    }
    fn same_data(&mut self, a: &V, b: &V, depth: u32) -> Result<bool> {
        use Item::*;
        let d = self.tick(depth)?;
        self.tick(depth)?;
        for value in [a, b] {
            self.charge(
                32 + match &**value {
                    Scalar(
                        Value::Text(s) | Value::Bigint(s) | Value::Decimal(s) | Value::Binary(s),
                    ) => s.len(),
                    // Reserve the entire width, including the per-element
                    // value slots. Nested payloads are examined one at a time.
                    List(xs) => xs.len() * (8 + 32),
                    Record(layout, xs) => {
                        layout.name.len()
                            + xs.len() * 96
                            + layout.fields.iter().map(String::len).sum::<usize>()
                    }
                    Index(xs) | Set(xs) => xs.keys().map(Key::cost).sum(),
                    Union(n, k, _) => n.len() + k.len(),
                    _ => 0,
                },
            )?;
        }
        Ok(match (&**a, &**b) {
            (Scalar(x), Scalar(y)) => x == y,
            (Pair(x, y), Pair(u, v)) => self.same_data(x, u, d)? && self.same_data(y, v, d)?,
            (Either(k, x), Either(l, y)) => k == l && self.same_data(x, y, d)?,
            (Union(n, k, x), Union(m, l, y)) => n == m && k == l && self.same_data(x, y, d)?,
            (Record(n, x), Record(m, y)) if n == m => {
                for (left, right) in x.iter().zip(y) {
                    if !self.same_data(left, right, d)? {
                        return Ok(false);
                    }
                }
                true
            }
            (Index(x), Index(y)) | (Set(x), Set(y)) => self.same_entries(x, y, d)?,
            (List(x), List(y)) if x.len() == y.len() => {
                let before = self.room;
                for (left, right) in x.iter().zip(y) {
                    // Both value slots are already in the list reservation.
                    self.room += 64;
                    if !self.same_data(left, right, d)? {
                        return Ok(false);
                    }
                    self.room = before;
                }
                true
            }
            (Function(..) | Partial(..) | Deferred(..), _)
            | (_, Function(..) | Partial(..) | Deferred(..)) => return Err(Fault::Type),
            _ => false,
        })
    }
    fn same_entries<K: Ord>(
        &mut self,
        x: &BTreeMap<K, V>,
        y: &BTreeMap<K, V>,
        depth: u32,
    ) -> Result<bool> {
        if x.len() != y.len() {
            return Ok(false);
        }
        for ((k, left), (l, right)) in x.iter().zip(y) {
            if k != l || !self.same_data(left, right, depth)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
    fn argument_frame(&mut self, parent: Id, value: V) -> Result<Id> {
        self.charge(96)?;
        let frame = self.frames.len();
        self.frames.push(Frame {
            parent,
            slots: vec![Binding::Ready(value)],
        });
        Ok(frame)
    }
    fn release_frames(&mut self, base: usize, value: &V) {
        let keep = base.max(self.pinned).max(value.0.keep);
        for frame in self.frames.drain(keep..) {
            self.room += 64 + 32 * frame.slots.len();
        }
    }
    fn eval(&mut self, id: Id, env: Id, depth: u32) -> Result<V> {
        let base = self.frames.len();
        // Defer strict arithmetic on the right spine. A structural recursion
        // over a list can now unwind its operations in order without using
        // one native stack frame per element. Each pending call costs space
        // and is charged normal application fuel when it runs.
        let mut pending = Vec::new();
        let mut candidate = None;
        let mut result = self.expression(id, env, depth, &mut pending, &mut candidate)?;
        while let Some(fun) = pending.pop() {
            result = self.apply(fun, result, depth)?;
            self.room += 64;
        }
        self.release_frames(base, &result);
        if let Some((function, arg, start)) = candidate
            && start - self.fuel >= 1024
            && result.0.keep == 0
            && let Item::Scalar(Value::Text(text)) = &*arg
        {
            let bytes = 128 + text.len();
            if self.memo_bytes + bytes <= MAX_BYTES / 32 && self.room > MAX_BYTES / 2 {
                self.charge(bytes)?;
                self.memo_bytes += bytes;
                self.memo
                    .entry(function)
                    .or_default()
                    .insert(text.clone(), result.clone());
            }
        }
        Ok(result)
    }
    fn expression(
        &mut self,
        mut id: Id,
        mut env: Id,
        depth: u32,
        pending: &mut Vec<V>,
        candidate: &mut Option<(Id, V, u64)>,
    ) -> Result<V> {
        use Code::*;
        // Reuse this stack frame for let bodies and tail calls. Function
        // arguments still use bounded depth and closures keep lexical scope.
        let base = self.frames.len();
        loop {
            if let Let(bindings, body) = &self.code[id] {
                self.tick(depth)?;
                self.charge(64 + bindings.len() * 32)?;
                self.frames.push(Frame::scope(env, bindings));
                env = self.frames.len() - 1;
                id = *body;
                continue;
            }
            let Apply(f, x) = &self.code[id] else { break };
            let d = self.tick(depth)?;
            let fun = self.eval(*f, env, d)?;
            if let Item::Partial(op, args) = &*fun {
                use crate::Primitive::{Add, Bind, If, Mul, OptBind, OptMatch, Sub};
                match op {
                    If if args.len() == 2 => {
                        self.tick(d)?;
                        let Item::Scalar(Value::Bool(cond)) = &*args[0] else {
                            return Err(Fault::Type);
                        };
                        if !cond {
                            id = *x;
                        } else if let Item::Deferred(code, parent) = *args[1] {
                            id = code;
                            env = parent;
                        } else {
                            return Ok(args[1].clone());
                        }
                        continue;
                    }
                    Bind | OptBind
                        if args.len() == 1
                            && let Lambda(body) = self.code[*x] =>
                    {
                        self.tick(d)?; // lambda
                        self.tick(d)?; // bind
                        let value = match op {
                            Bind => match &*args[0] {
                                Item::Either(true, v) => Some(v),
                                Item::Either(false, _) => None,
                                _ => return Err(Fault::Type),
                            },
                            _ => as_optional(&args[0])?,
                        };
                        let Some(value) = value else {
                            return Ok(args[0].clone());
                        };
                        self.tick(d)?;
                        env = self.argument_frame(env, value.clone())?;
                        id = body;
                        continue;
                    }
                    Add | Sub | Mul if args.len() == 1 && matches!(self.code[*x], Apply(..)) => {
                        self.charge(64)?;
                        pending.push(fun);
                        id = *x;
                        continue;
                    }
                    OptMatch
                        if args.len() == 2
                            && let Lambda(body) = self.code[*x] =>
                    {
                        // The selected lambda is in tail position.
                        self.tick(d)?; // lambda
                        self.tick(d)?; // match
                        let Some(value) = as_optional(&args[0])? else {
                            return Ok(args[1].clone());
                        };
                        self.tick(d)?; // callback
                        env = self.argument_frame(env, value.clone())?;
                        id = body;
                        continue;
                    }
                    _ => (),
                }
            }
            if let Item::Function(code, parent) = &*fun
                && let Lambda(body) = self.code[*code]
                && !self
                    .scalar
                    .is_some_and(|kernels| *parent == 0 && kernels.lookup(*code).is_some())
            {
                let arg = self.eval(*x, env, d)?;
                self.tick(d)?;
                // A closed function has no local captures. Remember expensive
                // pure applications only within this invocation, and only if
                // the entire expression returns that application unchanged.
                if *parent == 0
                    && let Item::Scalar(Value::Text(text)) = &*arg
                    && text.len() <= 4096
                    && !matches!(self.code[body], Lambda(..))
                {
                    if let Some(value) = self.memo.get(code).and_then(|m| m.get(text)) {
                        return Ok(value.clone());
                    }
                    if candidate.is_none() && pending.is_empty() {
                        *candidate = Some((*code, arg.clone(), self.fuel));
                    }
                }
                // In tail position only the callee and argument can still
                // refer to our local frames. Pending operations can capture
                // intermediate environments, so leave those to eval.
                if pending.is_empty() && self.frames.len() > base {
                    self.release_frames(base.max(*parent + 1), &arg);
                }
                env = self.argument_frame(*parent, arg)?;
                id = body;
                continue;
            }
            let arg = if matches!(&*fun,Item::Partial(crate::Primitive::If | crate::Primitive::And | crate::Primitive::Or,args) if !args.is_empty())
            {
                V::new(Item::Deferred(*x, env))?
            } else {
                self.eval(*x, env, d)?
            };
            return self.apply(fun, arg, d);
        }
        let d = self.tick(depth)?;
        let mut bytes = 0;
        let output = match &self.code[id] {
            Literal(x) => return self.input(x),
            Strict(op, a, b) => {
                let a = self.eval(*a, env, d)?;
                return match b {
                    None => self.primitive(*op, &[a], d),
                    Some(b) => {
                        let b = self.eval(*b, env, d)?;
                        self.primitive(*op, &[a, b], d)
                    }
                };
            }
            Slot(level, slot) => {
                let mut at = env;
                for _ in 0..*level {
                    at = self.frames[at].parent
                }
                return self.force(at, *slot, d);
            }
            Lambda(_) | Project(..) | Cases(..) => Item::Function(id, env),
            Primitive(crate::Primitive::EmptyMap) => Item::Index(BTreeMap::new()),
            Primitive(crate::Primitive::EmptySet) => Item::Set(BTreeMap::new()),
            Primitive(op) => Item::Partial(*op, vec![]),
            Let(..) | Apply(..) => unreachable!("handled in tail loop"),
            Pair(a, b) => Item::Pair(self.eval(*a, env, d)?, self.eval(*b, env, d)?),
            List(xs) => {
                bytes = xs.len() * 8;
                self.charge(bytes)?;
                Item::List(
                    xs.iter()
                        .map(|x| self.eval(*x, env, d))
                        .collect::<Result<_>>()?,
                )
            }
            Record(layout, fields) => {
                bytes = std::mem::size_of::<Item>() + fields.len() * std::mem::size_of::<V>();
                self.charge(bytes)?;
                let values = fields
                    .iter()
                    .map(|x| self.eval(*x, env, d))
                    .collect::<Result<_>>()?;
                Item::Record(layout.clone(), values)
            }
            Inject(n, k, x) => {
                bytes = n.len() + k.len();
                self.charge(bytes)?;
                Item::Union(n.clone(), k.clone(), self.eval(*x, env, d)?)
            }
            Either(right, x) => Item::Either(*right, self.eval(*x, env, d)?),
        };
        self.charged_value(output, bytes)
    }
    fn charged_value(&self, item: Item, bytes: usize) -> Result<V> {
        let mut v = V::new(item)?;
        if bytes > 0 {
            Rc::get_mut(&mut v.0).unwrap().credit = Some(Credit(self.returned.clone(), bytes));
        }
        Ok(v)
    }
    fn apply(&mut self, f: V, x: V, depth: u32) -> Result<V> {
        let d = self.tick(depth)?;
        match &*f {
            Item::Function(id, env) => match &self.code[*id] {
                Code::Lambda(body) => {
                    if *env == 0
                        && let Some(kernels) = self.scalar
                        && let Some((slot, cost)) = kernels.lookup(*id)
                    {
                        let Item::Scalar(Value::Int64(n)) = &*x else {
                            return Err(Fault::Type);
                        };
                        self.spend(cost)?;
                        return V::new(Item::Scalar(Value::Int64(
                            kernels
                                .run(slot, n.parse().map_err(|_| Fault::Type)?)
                                .to_string(),
                        )));
                    }
                    let i = self.argument_frame(*env, x)?;
                    let answer = self.eval(*body, i, d)?;
                    self.release_frames(i, &answer);
                    Ok(answer)
                }
                Code::Project(n, k) => match &*x {
                    Item::Record(layout, values) if &layout.name == n => {
                        let slot = layout.fields.binary_search(k).map_err(|_| Fault::Type)?;
                        Ok(values[slot].clone())
                    }
                    _ => Err(Fault::Type),
                },
                Code::Cases(n, arms, fallback) => match &*x {
                    Item::Union(ty, arm, v) if ty == n => {
                        let Some(body) = arms.get(arm) else {
                            return self.eval(fallback.ok_or(Fault::Type)?, *env, d);
                        };
                        let branch = self.eval(*body, *env, d)?;
                        self.apply(branch, v.clone(), d)
                    }
                    _ => Err(Fault::Type),
                },
                _ => Err(Fault::Type),
            },
            Item::Partial(op, args) => {
                let mut values = args.clone();
                values.push(x);
                if values.len() < op.arity() {
                    return V::new(Item::Partial(*op, values));
                }
                self.primitive(*op, &values, d)
            }
            _ => Err(Fault::Type),
        }
    }
    fn primitive(&mut self, op: Primitive, args: &[V], d: u32) -> Result<V> {
        use Primitive::*;
        let a = &args[0];
        match op {
            EmptyMap | EmptySet => Err(Fault::Type),
            ToBinary | FromBinary => {
                let (s, wrap): (&String, fn(String) -> Value) = match (op, &**a) {
                    (ToBinary, Item::Scalar(Value::Text(s))) => (s, Value::Binary),
                    (FromBinary, Item::Scalar(Value::Binary(s))) => (s, Value::Text),
                    _ => return Err(Fault::Type),
                };
                self.charge(s.len())?;
                let v = wrap(s.clone());
                if !v.valid() {
                    return Err(Fault::Type);
                }
                self.charged_value(Item::Scalar(v), s.len())
            }
            ParseFloat => {
                let Item::Scalar(Value::Text(s)) = &**a else {
                    return Err(Fault::Type);
                };
                let n = s.parse().ok().and_then(Float64::new);
                optional(
                    n.map(|n| V::new(Item::Scalar(Value::Float64(n))))
                        .transpose()?,
                )
            }
            BigToDecimal | DecimalToBig | FloatToDecimal => {
                let (value, len) = match (op, &**a) {
                    (BigToDecimal, Item::Scalar(Value::Bigint(s))) => {
                        self.charge(s.len())?;
                        (Value::Decimal(s.clone()), s.len())
                    }
                    (DecimalToBig, Item::Scalar(Value::Decimal(s))) => {
                        let whole = s.split_once('.').map_or(s.as_str(), |(w, _)| w);
                        let whole = if whole == "-0" { "0" } else { whole };
                        self.charge(whole.len())?;
                        (Value::Bigint(whole.into()), whole.len())
                    }
                    (FloatToDecimal, Item::Scalar(Value::Float64(n))) => {
                        let s = String::from(*n);
                        let len = s.len();
                        self.charge(len)?;
                        (Value::Decimal(s), len)
                    }
                    _ => return Err(Fault::Type),
                };
                self.charged_value(Item::Scalar(value), len)
            }
            DecimalToFloat => {
                let Item::Scalar(Value::Decimal(s)) = &**a else {
                    return Err(Fault::Type);
                };
                let n = s.parse().ok().and_then(Float64::new).ok_or(Fault::Limit)?;
                V::new(Item::Scalar(Value::Float64(n)))
            }
            Floor | Truncate | FloatAdd | FloatSub | FloatMul | Divide | Pow => {
                let number = |v: &V| match &**v {
                    Item::Scalar(Value::Float64(n)) => Ok(n.get()),
                    _ => Err(Fault::Type),
                };
                let x = number(a)?;
                let result = match op {
                    Floor => x.floor(),
                    Truncate => x.trunc(),
                    FloatAdd => x + number(&args[1])?,
                    FloatSub => x - number(&args[1])?,
                    FloatMul => x * number(&args[1])?,
                    Divide => x / number(&args[1])?,
                    Pow => x.powf(number(&args[1])?),
                    _ => return Err(Fault::Type),
                };
                V::new(Item::Scalar(Value::Float64(
                    Float64::new(result).ok_or(Fault::Limit)?,
                )))
            }
            Matches => {
                let (Item::Scalar(Value::Text(pattern)), Item::Scalar(Value::Text(input))) =
                    (&**a, &*args[1])
                else {
                    return Err(Fault::Type);
                };
                boolean(self.matches(pattern, input, d)?)
            }
            PrintBoolean => {
                let Item::Scalar(Value::Bool(b)) = &**a else {
                    return Err(Fault::Type);
                };
                V::new(Item::Scalar(Value::Text(b.to_string())))
            }
            PrintString => {
                let Item::Scalar(Value::Text(s)) = &**a else {
                    return Err(Fault::Type);
                };
                self.charge(2 + 4 * s.len())?;
                self.charged_value(Item::Scalar(Value::Text(text::quote(s))), 2 + 4 * s.len())
            }
            Group => {
                let Item::List(xs) = &**a else {
                    return Err(Fault::Type);
                };
                let mut groups = vec![];
                let mut start = 0;
                while start < xs.len() {
                    let mut stop = start + 1;
                    while stop < xs.len() && self.equal(&xs[start], &xs[stop], d)? {
                        stop += 1
                    }
                    self.charge(64 + (stop - start) * 8)?;
                    groups.push(V::new(Item::List(xs[start..stop].to_vec()))?);
                    start = stop;
                }
                V::new(Item::List(groups))
            }
            Singleton => {
                let key = self.key(a)?;
                V::new(Item::Index(BTreeMap::from([(key, args[1].clone())])))
            }
            Difference => {
                let (left, right, make) = match (&**a, &*args[1]) {
                    (Item::Index(l), Item::Index(r)) => (l, r, Item::Index as fn(_) -> _),
                    (Item::Set(l), Item::Set(r)) => (l, r, Item::Set as fn(_) -> _),
                    _ => return Err(Fault::Type),
                };
                let mut out = BTreeMap::new();
                for (k, v) in left {
                    self.tick(d)?;
                    if !right.contains_key(k) {
                        self.charge(k.cost())?;
                        out.insert(k.clone(), v.clone());
                    }
                }
                V::new(make(out))
            }
            Odd | Even => {
                let n = match &**a {
                    Item::Scalar(Value::Int32(n)) => i64::from(*n),
                    Item::Scalar(Value::Int64(n)) => n.parse::<i64>().map_err(|_| Fault::Type)?,
                    _ => return Err(Fault::Type),
                };
                boolean((n % 2 != 0) == matches!(op, Odd))
            }
            Bimap => {
                let Item::Either(right, x) = &*args[2] else {
                    return Err(Fault::Type);
                };
                let y = self.apply(args[usize::from(*right)].clone(), x.clone(), d)?;
                V::new(Item::Either(*right, y))
            }
            OptApply => match (as_optional(a)?, as_optional(&args[1])?) {
                (Some(f), Some(x)) => optional(Some(self.apply(f.clone(), x.clone(), d)?)),
                _ => optional(None),
            },
            Uncons => {
                let Item::List(xs) = &**a else {
                    return Err(Fault::Type);
                };
                let Some((first, rest)) = xs.split_first() else {
                    return optional(None);
                };
                self.charge(rest.len() * 8 + 96)?;
                optional(Some(V::new(Item::Pair(
                    first.clone(),
                    self.charged_value(Item::List(rest.to_vec()), rest.len() * 8)?,
                ))?))
            }
            IndexEmpty => {
                let (Item::Index(m) | Item::Set(m)) = &**a else {
                    return Err(Fault::Type);
                };
                boolean(m.is_empty())
            }
            MapValues | FilterValues => {
                let Item::Index(m) = &*args[1] else {
                    return Err(Fault::Type);
                };
                let mut out = BTreeMap::new();
                for (key, v) in m {
                    let y = self.apply(a.clone(), v.clone(), d)?;
                    let value = if matches!(op, FilterValues) {
                        match &*y {
                            Item::Scalar(Value::Bool(true)) => v.clone(),
                            Item::Scalar(Value::Bool(false)) => continue,
                            _ => return Err(Fault::Type),
                        }
                    } else {
                        y
                    };
                    self.charge(key.cost())?;
                    out.insert(key.clone(), value);
                }
                V::new(Item::Index(out))
            }
            Lower | Upper => {
                let Item::Scalar(Value::Text(t)) = &**a else {
                    return Err(Fault::Type);
                };
                self.charge(3 * t.len())?;
                let converted = t
                    .chars()
                    .map(|c| text::change_case(c, matches!(op, Upper)))
                    .collect();
                self.charged_value(Item::Scalar(Value::Text(converted)), 3 * t.len())
            }
            Min | Max => {
                let b = &args[1];
                let right = if matches!(op, Min) {
                    self.compare_keys(a, b)?.is_gt()
                } else {
                    self.compare_keys(a, b)?.is_lt()
                };
                Ok(if right { b } else { a }.clone())
            }
            Partition => {
                let Item::List(xs) = &*args[1] else {
                    return Err(Fault::Type);
                };
                let slot = std::mem::size_of::<V>();
                self.charge(xs.len() * slot + 32)?;
                let (mut yes, mut no) = (Vec::new(), Vec::new());
                for x in xs {
                    match &*self.apply(a.clone(), x.clone(), d)? {
                        Item::Scalar(Value::Bool(true)) => yes.push(x.clone()),
                        Item::Scalar(Value::Bool(false)) => no.push(x.clone()),
                        _ => return Err(Fault::Type),
                    }
                }
                let list = |items: Vec<V>| {
                    let bytes = items.len() * slot;
                    self.charged_value(Item::List(items), bytes)
                };
                self.charged_value(Item::Pair(list(yes)?, list(no)?), 32)
            }
            DropWhile | Span => {
                let Item::List(xs) = &*args[1] else {
                    return Err(Fault::Type);
                };
                let mut n = 0;
                for x in xs {
                    match &*self.apply(a.clone(), x.clone(), d)? {
                        Item::Scalar(Value::Bool(true)) => n += 1,
                        Item::Scalar(Value::Bool(false)) => break,
                        _ => return Err(Fault::Type),
                    }
                }
                self.charge((xs.len() - n) * 8)?;
                let rest = self.charged_value(Item::List(xs[n..].to_vec()), (xs.len() - n) * 8)?;
                if matches!(op, Span) {
                    self.charge(n * 8 + 32)?;
                    V::new(Item::Pair(V::new(Item::List(xs[..n].to_vec()))?, rest))
                } else {
                    Ok(rest)
                }
            }
            SetSingleton => {
                let (key, bytes) = self.charged_key(a)?;
                self.charged_value(Item::Set(BTreeMap::from([(key, a.clone())])), bytes)
            }
            SetDelete => {
                let Item::Set(set) = &*args[1] else {
                    return Err(Fault::Type);
                };
                let key = self.key(a)?;
                let bytes = set.keys().map(Key::cost).sum();
                self.charge(bytes)?;
                let mut out = set.clone();
                out.remove(&key);
                self.charged_value(Item::Set(out), bytes)
            }
            Insert | SetInsert | Alter => {
                let m = match (op, &*args[args.len() - 1]) {
                    (Insert | Alter, Item::Index(m)) | (SetInsert, Item::Set(m)) => m,
                    _ => return Err(Fault::Type),
                };
                let bytes = m.keys().map(Key::cost).sum();
                self.charge(bytes)?;
                let mut out = m.clone();
                let (key, cost) = self.charged_key(&args[usize::from(matches!(op, Alter))])?;
                let bytes = bytes + cost;
                if matches!(op, Alter) {
                    let changed = self.apply(a.clone(), optional(m.get(&key).cloned())?, d)?;
                    if let Some(v) = as_optional(&changed)? {
                        out.insert(key, v.clone());
                    } else {
                        out.remove(&key);
                    }
                } else {
                    out.insert(
                        key,
                        if matches!(op, SetInsert) {
                            a.clone()
                        } else {
                            args[1].clone()
                        },
                    );
                }
                self.charged_value(
                    if matches!(op, SetInsert) {
                        Item::Set(out)
                    } else {
                        Item::Index(out)
                    },
                    bytes,
                )
            }
            MapFromList | SetFromList | Distinct | Sort | SortBy => {
                let Item::List(xs) = &*args[args.len() - 1] else {
                    return Err(Fault::Type);
                };
                let mut bytes = xs.len() * 32;
                self.charge(bytes)?;
                let mut idx = BTreeMap::new();
                let mut out = Vec::new();
                if matches!(op, Sort | SortBy) {
                    let mut keyed = Vec::with_capacity(xs.len());
                    for x in xs {
                        let k = if matches!(op, SortBy) {
                            self.apply(a.clone(), x.clone(), d)?
                        } else {
                            x.clone()
                        };
                        let (key, cost) = self.charged_key(&k)?;
                        bytes += cost;
                        keyed.push((key, x.clone()));
                    }
                    keyed.sort_by(|a, b| a.0.cmp(&b.0));
                    let sorted = keyed.into_iter().map(|(_, v)| v).collect();
                    self.room += bytes - xs.len() * 8;
                    return self.charged_value(Item::List(sorted), xs.len() * 8);
                }
                for x in xs {
                    let (k, v) = if matches!(op, MapFromList) {
                        let Item::Pair(k, v) = &**x else {
                            return Err(Fault::Type);
                        };
                        (k, v)
                    } else {
                        (x, x)
                    };
                    // Distinct requires equality. A record containing a map,
                    // set or either may have equality but lack an ordered Key.
                    // Keep the indexed path for keys and the first occurrence
                    // in both paths. Never swallow fuel or space exhaustion.
                    self.room += self.returned.take();
                    let before = self.room;
                    let (key, cost) = match self.charged_key(k) {
                        Err(Fault::Unsupported(kind)) if matches!(op, Distinct) && kind == "key type" => {
                            self.room = before;
                            // Check the first occurrence too (functions have no equality).
                            self.equal(v, v, d)?;
                            let mut seen = false;
                            for prior in &out {
                                if self.equal(prior, v, d)? {
                                    seen = true;
                                    break;
                                }
                            }
                            if !seen {
                                out.push(v.clone());
                            }
                            continue;
                        }
                        result => result?,
                    };
                    bytes += cost;
                    if idx.insert(key, v.clone()).is_none() && matches!(op, Distinct) {
                        out.push(v.clone());
                    }
                }
                self.charged_value(
                    if matches!(op, Distinct) {
                        Item::List(out)
                    } else if matches!(op, SetFromList) {
                        Item::Set(idx)
                    } else {
                        Item::Index(idx)
                    },
                    bytes,
                )
            }
            MapKeys | MapToList | MapSize => {
                let m = match (op, &**a) {
                    (_, Item::Index(m)) | (MapSize, Item::Set(m)) => m,
                    _ => return Err(Fault::Type),
                };
                if matches!(op, MapSize) {
                    let n = m.len().try_into().map_err(|_| Fault::Limit)?;
                    return V::new(Item::Scalar(Value::Int32(n)));
                }
                let mut items = Vec::new();
                for (k, v) in m {
                    self.charge(k.cost())?;
                    items.push(if matches!(op, MapToList) {
                        self.charge(96)?;
                        V::new(Item::Pair(k.value()?, v.clone()))?
                    } else {
                        k.value()?
                    });
                }
                V::new(Item::List(items))
            }
            MapDelete => {
                let Item::Index(m) = &*args[1] else {
                    return Err(Fault::Type);
                };
                let key = self.key(a)?;
                if !m.contains_key(&key) {
                    return Ok(args[1].clone());
                }
                for k in m.keys() {
                    self.charge(k.cost())?;
                }
                let mut out = m.clone();
                out.remove(&key);
                V::new(Item::Index(out))
            }
            SetToList | MapElems => {
                let m = match (op, &**a) {
                    (SetToList, Item::Set(m)) | (MapElems, Item::Index(m)) => m,
                    _ => return Err(Fault::Type),
                };
                self.charge(m.len() * 8)?;
                self.charged_value(Item::List(m.values().cloned().collect()), m.len() * 8)
            }
            MapUnion => {
                let (first, second, make) = match (&**a, &*args[1]) {
                    (Item::Index(x), Item::Index(y)) => (x, y, Item::Index as fn(_) -> Item),
                    (Item::Set(x), Item::Set(y)) => (x, y, Item::Set as fn(_) -> Item),
                    _ => return Err(Fault::Type),
                };
                let mut out = BTreeMap::new();
                for (key, v) in second.iter().chain(first) {
                    self.charge(key.cost())?;
                    out.insert(key.clone(), v.clone());
                }
                V::new(make(out))
            }
            MapMember | SetMember | Lookup | FindDefault => {
                let pos = usize::from(matches!(op, FindDefault));
                let m = match (op, &*args[pos + 1]) {
                    (SetMember, Item::Set(m))
                    | (MapMember | Lookup | FindDefault, Item::Index(m)) => m,
                    _ => return Err(Fault::Type),
                };
                self.room += self.returned.take();
                let before = self.room;
                let val = m.get(&self.key(&args[pos])?);
                self.room = before;
                match op {
                    Lookup => optional(val.cloned()),
                    FindDefault => Ok(val.unwrap_or(a).clone()),
                    _ => boolean(val.is_some()),
                }
            }
            At => {
                let (Item::Scalar(Value::Int32(i)), Item::List(xs)) = (&**a, &*args[1]) else {
                    return Err(Fault::Type);
                };
                optional(xs.get(*i as usize).cloned())
            }
            Zip | ZipWith => {
                let offset = args.len() - 2;
                let (Item::List(xs), Item::List(ys)) = (&*args[offset], &*args[offset + 1]) else {
                    return Err(Fault::Type);
                };
                self.charge(xs.len().min(ys.len()) * 64)?;
                let mut out = Vec::new();
                for (x, y) in xs.iter().zip(ys) {
                    out.push(if matches!(op, Zip) {
                        self.charged_value(Item::Pair(x.clone(), y.clone()), 56)?
                    } else {
                        let base = self.frames.len();
                        let f = self.apply(a.clone(), x.clone(), d)?;
                        let result = self.apply(f, y.clone(), d)?;
                        self.release_frames(base, &result);
                        result
                    });
                }
                let slot = if matches!(op, Zip) { 8 } else { 64 };
                self.charged_value(Item::List(out), xs.len().min(ys.len()) * slot)
            }
            Filter | ListBind | Givens | MapOptional => {
                let Item::List(xs) = &*args[usize::from(matches!(op, Filter | MapOptional))] else {
                    return Err(Fault::Type);
                };
                self.charge(xs.len() * 8)?;
                let mut out = Vec::new();
                for x in xs {
                    if matches!(op, MapOptional) {
                        if let Some(v) = as_optional(&self.apply(a.clone(), x.clone(), d)?)? {
                            out.push(v.clone())
                        }
                    } else if matches!(op, Givens) {
                        let Item::Union(t, k, val) = &**x else {
                            return Err(Fault::Type);
                        };
                        if t != "hydra.optional" {
                            return Err(Fault::Type);
                        }
                        match k.as_str() {
                            "given" => out.push(val.clone()),
                            "none" => (),
                            _ => return Err(Fault::Type),
                        }
                    } else if matches!(op, Filter) {
                        let pred = self.apply(a.clone(), x.clone(), d)?;
                        let Item::Scalar(Value::Bool(keep)) = &*pred else {
                            return Err(Fault::Type);
                        };
                        if *keep {
                            out.push(x.clone())
                        }
                    } else {
                        let row = self.apply(args[1].clone(), x.clone(), d)?;
                        let Item::List(items) = &*row else {
                            return Err(Fault::Type);
                        };
                        self.charge(items.len() * 8)?;
                        out.extend_from_slice(items);
                    }
                }
                let bytes = xs.len() * 8
                    + if matches!(op, ListBind) {
                        out.len() * 8
                    } else {
                        0
                    };
                self.charged_value(Item::List(out), bytes)
            }
            StringLength | Parse64 | Parse32 => {
                let Item::Scalar(Value::Text(t)) = &**a else {
                    return Err(Fault::Type);
                };
                if matches!(op, StringLength) {
                    V::new(Item::Scalar(Value::Int32(
                        t.chars().count().try_into().map_err(|_| Fault::Limit)?,
                    )))
                } else if matches!(op, Parse32) {
                    optional(
                        text::parse(t)
                            .and_then(|n| i32::try_from(n).ok())
                            .map(|n| V::new(Item::Scalar(Value::Int32(n))))
                            .transpose()?,
                    )
                } else {
                    optional(
                        text::parse(t)
                            .map(|n| V::new(Item::Scalar(Value::Int64(n.to_string()))))
                            .transpose()?,
                    )
                }
            }
            FromList => {
                let Item::List(xs) = &**a else {
                    return Err(Fault::Type);
                };
                self.charge(xs.len() * 4)?;
                let mut t = String::new();
                for x in xs {
                    let Item::Scalar(Value::Int32(i)) = &**x else {
                        return Err(Fault::Type);
                    };
                    t.push(char::from_u32(*i as u32).ok_or(Fault::Type)?);
                }
                self.charged_value(Item::Scalar(Value::Text(t)), xs.len() * 4)
            }
            Range => {
                let (Item::Scalar(Value::Int32(start)), Item::Scalar(Value::Int32(end))) =
                    (&**a, &*args[1])
                else {
                    return Err(Fault::Type);
                };
                self.charge((*start..*end).len().saturating_mul(64))?;
                V::new(Item::List(
                    (*start..*end)
                        .map(|n| V::new(Item::Scalar(Value::Int32(n))))
                        .collect::<Result<_>>()?,
                ))
            }
            Negate | Abs | BigTo32 | I64ToBig | Signum => V::new(Item::Scalar(match (op, &**a) {
                (Abs, Item::Scalar(Value::Float64(n))) => {
                    Value::Float64(Float64::new(n.get().abs()).ok_or(Fault::Limit)?)
                }
                (Abs, Item::Scalar(Value::Bigint(n))) => {
                    let Some(digits) = n.strip_prefix('-') else {
                        return Ok(a.clone());
                    };
                    self.charge(digits.len())?;
                    return self
                        .charged_value(Item::Scalar(Value::Bigint(digits.into())), digits.len());
                }
                (Negate | Signum, Item::Scalar(Value::Bigint(n))) => {
                    let n = n.parse::<i128>().map_err(|_| Fault::Limit)?;
                    let v = match op {
                        Negate => n.checked_neg(),
                        _ => Some(n.signum()),
                    };
                    Value::Bigint(v.ok_or(Fault::Limit)?.to_string())
                }
                (Signum, Item::Scalar(Value::Int32(n))) => Value::Int32(n.signum()),
                (Signum, Item::Scalar(Value::Int64(n))) => Value::Int64(
                    n.parse::<i64>()
                        .map_err(|_| Fault::Type)?
                        .signum()
                        .to_string(),
                ),
                (Abs, Item::Scalar(Value::Int32(n))) => Value::Int32(n.wrapping_abs()),
                (Abs, Item::Scalar(Value::Int64(n))) => Value::Int64(
                    n.parse::<i64>()
                        .map_err(|_| Fault::Type)?
                        .wrapping_abs()
                        .to_string(),
                ),
                (Negate, Item::Scalar(Value::Int32(n))) => Value::Int32(n.wrapping_neg()),
                (Negate, Item::Scalar(Value::Int64(n))) => Value::Int64(
                    n.parse::<i64>()
                        .map_err(|_| Fault::Type)?
                        .wrapping_neg()
                        .to_string(),
                ),
                (BigTo32, Item::Scalar(Value::Bigint(n))) => {
                    Value::Int32(n.parse::<i128>().map_err(|_| Fault::Limit)? as i32)
                }
                (I64ToBig, Item::Scalar(Value::Int64(n))) => Value::Bigint(n.clone()),
                _ => return Err(Fault::Type),
            })),
            Join | Concat | Concat2 => {
                fn text(v: &V) -> Result<&str> {
                    match &**v {
                        Item::Scalar(Value::Text(s)) => Ok(s),
                        _ => Err(Fault::Type),
                    }
                }
                let separator = if matches!(op, Join) { text(a)? } else { "" };
                let parts: &[V] = if matches!(op, Concat2) {
                    args
                } else {
                    let Item::List(xs) = &*args[op.arity() - 1] else {
                        return Err(Fault::Type);
                    };
                    xs
                };
                let mut result = String::new();
                for (i, part) in parts.iter().enumerate() {
                    let s = text(part)?;
                    if i > 0 {
                        self.charge(separator.len())?;
                        result.push_str(separator);
                    }
                    self.charge(s.len())?;
                    result.push_str(s);
                }
                let bytes = result.len();
                self.charged_value(Item::Scalar(Value::Text(result)), bytes)
            }
            Equal => boolean(self.equal(a, &args[1], d)?),
            Gte | Lte | Lt | Gt => {
                let ord = match (&**a, &*args[1]) {
                    (Item::Scalar(Value::Int32(x)), Item::Scalar(Value::Int32(y))) => x.cmp(y),
                    (Item::Scalar(Value::Int64(x)), Item::Scalar(Value::Int64(y))) => x
                        .parse::<i64>()
                        .map_err(|_| Fault::Type)?
                        .cmp(&y.parse::<i64>().map_err(|_| Fault::Type)?),
                    _ => self.compare_keys(a, &args[1])?,
                };
                boolean(match op {
                    Gte => ord.is_ge(),
                    Lte => ord.is_le(),
                    Lt => ord.is_lt(),
                    _ => ord.is_gt(),
                })
            }
            And | Or | Not => {
                let Item::Scalar(Value::Bool(x)) = &**a else {
                    return Err(Fault::Type);
                };
                if matches!(op, Not) {
                    return V::new(Item::Scalar(Value::Bool(!x)));
                }
                if *x == matches!(op, Or) {
                    return Ok(a.clone());
                }
                let next = match *args[1] {
                    Item::Deferred(id, env) => self.eval(id, env, d)?,
                    _ => args[1].clone(),
                };
                if !matches!(*next, Item::Scalar(Value::Bool(_))) {
                    return Err(Fault::Type);
                }
                Ok(next)
            }
            SplitOn => {
                let (Item::Scalar(Value::Text(sep)), Item::Scalar(Value::Text(s))) =
                    (&**a, &*args[1])
                else {
                    return Err(Fault::Type);
                };
                let mut parts = Vec::new();
                for part in s.split(sep).take(if sep.is_empty() {
                    s.chars().count() + 1
                } else {
                    usize::MAX
                }) {
                    self.charge(64 + part.len())?;
                    parts.push(
                        self.charged_value(
                            Item::Scalar(Value::Text(part.into())),
                            64 + part.len(),
                        )?,
                    );
                }
                V::new(Item::List(parts))
            }
            Init => {
                let Item::List(xs) = &**a else {
                    return Err(Fault::Type);
                };
                let Some((_, prefix)) = xs.split_last() else {
                    return optional(None);
                };
                let bytes = prefix.len() * 8;
                self.charge(bytes)?;
                optional(Some(
                    self.charged_value(Item::List(prefix.to_vec()), bytes)?,
                ))
            }
            Head | Last => {
                let Item::List(xs) = &**a else {
                    return Err(Fault::Type);
                };
                optional(
                    if matches!(op, Head) {
                        xs.first()
                    } else {
                        xs.last()
                    }
                    .cloned(),
                )
            }
            Flatten | Append => {
                let parts = if matches!(op, Append) {
                    args
                } else {
                    let Item::List(xs) = &**a else {
                        return Err(Fault::Type);
                    };
                    xs.as_slice()
                };
                let mut out = Vec::new();
                for xs in parts {
                    let Item::List(xs) = &**xs else {
                        return Err(Fault::Type);
                    };
                    self.charge(xs.len() * 8)?;
                    out.extend_from_slice(xs);
                }
                let bytes = out.len() * 8;
                self.charged_value(Item::List(out), bytes)
            }
            ListMap => {
                let Item::List(xs) = &*args[1] else {
                    return Err(Fault::Type);
                };
                self.charge(xs.len() * 8)?;
                let mut out = Vec::with_capacity(xs.len());
                for x in xs {
                    out.push(self.apply(a.clone(), x.clone(), d)?);
                }
                self.charged_value(Item::List(out), xs.len() * 8)
            }
            Replicate => {
                let Item::Scalar(Value::Int32(n)) = &**a else {
                    return Err(Fault::Type);
                };
                let count = (*n).max(0) as usize;
                let bytes = count.saturating_mul(std::mem::size_of::<V>());
                self.charge(bytes)?;
                self.charged_value(Item::List(vec![args[1].clone(); count]), bytes)
            }
            Take | Drop => {
                let (Item::Scalar(Value::Int32(n)), Item::List(xs)) = (&**a, &*args[1]) else {
                    return Err(Fault::Type);
                };
                let count = ((*n).max(0) as usize).min(xs.len());
                if matches!(op, Drop) {
                    self.charge((xs.len() - count) * 8)?;
                    return self
                        .charged_value(Item::List(xs[count..].to_vec()), (xs.len() - count) * 8);
                }
                if count == xs.len() {
                    return Ok(args[1].clone());
                }
                self.charge(count * 8)?;
                self.charged_value(Item::List(xs[..count].to_vec()), count * 8)
            }
            ToList => {
                let Item::Scalar(Value::Text(s)) = &**a else {
                    return Err(Fault::Type);
                };
                self.charge(s.len() * 64)?;
                self.charged_value(
                    Item::List(
                        s.chars()
                            .map(|c| self.charged_value(Item::Scalar(Value::Int32(c as i32)), 56))
                            .collect::<Result<_>>()?,
                    ),
                    s.len() * 8,
                )
            }
            PrintBigint => {
                let Item::Scalar(Value::Bigint(n)) = &**a else {
                    return Err(Fault::Type);
                };
                self.charge(n.len())?;
                self.charged_value(Item::Scalar(Value::Text(n.clone())), n.len())
            }
            Print32 | Print64 | ToBig | ToI64 => {
                let v = match (op, &**a) {
                    (Print32, Item::Scalar(Value::Int32(n))) => Value::Text(n.to_string()),
                    (Print64, Item::Scalar(Value::Int64(n))) => Value::Text(n.clone()),
                    (ToBig, Item::Scalar(Value::Int32(n))) => Value::Bigint(n.to_string()),
                    (ToI64, Item::Scalar(Value::Bigint(n))) => Value::Int64(
                        (n.parse::<i128>().map_err(|_| Fault::Limit)? as i64).to_string(),
                    ),
                    _ => return Err(Fault::Type),
                };
                V::new(Item::Scalar(v))
            }
            Mod | Div | Rem => {
                if let (Item::Scalar(Value::Bigint(x)), Item::Scalar(Value::Bigint(y))) =
                    (&**a, &*args[1])
                {
                    let x = x.parse::<i128>().map_err(|_| Fault::Limit)?;
                    let y = y.parse::<i128>().map_err(|_| Fault::Limit)?;
                    if y == 0 {
                        return optional(None);
                    }
                    let r = x.checked_rem(y).ok_or(Fault::Limit)?;
                    let adjust = r != 0 && (r < 0) != (y < 0);
                    let value = match op {
                        Rem => r,
                        Mod => {
                            if adjust {
                                r + y
                            } else {
                                r
                            }
                        }
                        _ => x / y - i128::from(adjust),
                    };
                    return optional(Some(V::new(Item::Scalar(Value::Bigint(
                        value.to_string(),
                    )))?));
                }
                let (x, y, wide) = match (&**a, &*args[1]) {
                    (Item::Scalar(Value::Int32(x)), Item::Scalar(Value::Int32(y))) => {
                        (*x as i128, *y as i128, false)
                    }
                    (Item::Scalar(Value::Int64(x)), Item::Scalar(Value::Int64(y))) => (
                        x.parse::<i64>().map_err(|_| Fault::Type)? as i128,
                        y.parse::<i64>().map_err(|_| Fault::Type)? as i128,
                        true,
                    ),
                    _ => return Err(Fault::Type),
                };
                if y == 0 {
                    return optional(None);
                }
                let r = x % y;
                let m = if r != 0 && (r < 0) != (y < 0) {
                    r + y
                } else {
                    r
                };
                let n = match op {
                    Rem => r,
                    Mod => m,
                    _ => (x - m) / y,
                };
                optional(Some(V::new(Item::Scalar(if wide {
                    Value::Int64((n as i64).to_string())
                } else {
                    Value::Int32(n as i32)
                }))?))
            }
            IsEmpty | Length | Reverse => {
                let Item::List(xs) = &**a else {
                    return Err(Fault::Type);
                };
                match op {
                    IsEmpty => boolean(xs.is_empty()),
                    Length => V::new(Item::Scalar(Value::Int32(
                        xs.len().try_into().map_err(|_| Fault::Limit)?,
                    ))),
                    _ => {
                        self.charge(xs.len() * 8)?;
                        V::new(Item::List(xs.iter().rev().cloned().collect()))
                    }
                }
            }
            Find | Member => {
                let Item::List(xs) = &*args[1] else {
                    return Err(Fault::Type);
                };
                let member = matches!(op, Member);
                for x in xs {
                    if member {
                        if self.equal(a, x, d)? {
                            return boolean(true);
                        }
                    } else {
                        match &*self.apply(a.clone(), x.clone(), d)? {
                            Item::Scalar(Value::Bool(true)) => return optional(Some(x.clone())),
                            Item::Scalar(Value::Bool(false)) => {}
                            _ => return Err(Fault::Type),
                        }
                    }
                }
                if member {
                    boolean(false)
                } else {
                    optional(None)
                }
            }
            IsNone | IsGiven | OptMap | OptMatch | DefaultValue | OptBind | OptionalList => {
                let Item::Union(ty, k, x) =
                    &*args[usize::from(matches!(op, OptMap | DefaultValue))]
                else {
                    return Err(Fault::Type);
                };
                if ty != "hydra.optional" || !matches!(k.as_str(), "given" | "none") {
                    return Err(Fault::Type);
                }
                match (op, k.as_str()) {
                    (IsNone, _) => boolean(k == "none"),
                    (IsGiven, _) => boolean(k == "given"),
                    (OptionalList, "none") => V::new(Item::List(vec![])),
                    (OptionalList, _) => V::new(Item::List(vec![x.clone()])),
                    (DefaultValue, "none") => Ok(a.clone()),
                    (DefaultValue, _) => Ok(x.clone()),
                    (OptBind, "none") => optional(None),
                    (OptBind, _) => self.apply(args[1].clone(), x.clone(), d),
                    (OptMap, "none") => optional(None),
                    (OptMap, _) => optional(Some(self.apply(a.clone(), x.clone(), d)?)),
                    (OptMatch, "none") => Ok(args[1].clone()),
                    _ => self.apply(args[2].clone(), x.clone(), d),
                }
            }
            Add | Sub | Mul => {
                let value = match (&**a, &*args[1]) {
                    (Item::Scalar(Value::Float64(x)), Item::Scalar(Value::Float64(y))) => {
                        let result = match op {
                            Add => x.get() + y.get(),
                            Mul => x.get() * y.get(),
                            _ => x.get() - y.get(),
                        };
                        Value::Float64(Float64::new(result).ok_or(Fault::Limit)?)
                    }
                    (Item::Scalar(Value::Bigint(x)), Item::Scalar(Value::Bigint(y))) => {
                        let x = x.parse::<i128>().map_err(|_| Fault::Limit)?;
                        let y = y.parse::<i128>().map_err(|_| Fault::Limit)?;
                        let v = match op {
                            Mul => x.checked_mul(y),
                            Add => x.checked_add(y),
                            _ => x.checked_sub(y),
                        };
                        Value::Bigint(v.ok_or(Fault::Limit)?.to_string())
                    }
                    (Item::Scalar(Value::Int32(x)), Item::Scalar(Value::Int32(y))) => {
                        Value::Int32(if matches!(op, Mul) {
                            x.wrapping_mul(*y)
                        } else if matches!(op, Add) {
                            x.wrapping_add(*y)
                        } else {
                            x.wrapping_sub(*y)
                        })
                    }
                    (Item::Scalar(Value::Int64(x)), Item::Scalar(Value::Int64(y))) => {
                        let x = x.parse::<i64>().map_err(|_| Fault::Type)?;
                        let y = y.parse::<i64>().map_err(|_| Fault::Type)?;
                        Value::Int64(
                            if matches!(op, Mul) {
                                x.wrapping_mul(y)
                            } else if matches!(op, Add) {
                                x.wrapping_add(y)
                            } else {
                                x.wrapping_sub(y)
                            }
                            .to_string(),
                        )
                    }
                    _ => return Err(Fault::Type),
                };
                V::new(Item::Scalar(value))
            }
            If => {
                let Item::Scalar(Value::Bool(cond)) = &**a else {
                    return Err(Fault::Type);
                };
                let selected = &args[if *cond { 1 } else { 2 }];
                if let Item::Deferred(id, env) = **selected {
                    self.eval(id, env, d)
                } else {
                    Ok(selected.clone())
                }
            }
            Pair => V::new(Item::Pair(a.clone(), args[1].clone())),
            First | Second => match &**a {
                Item::Pair(x, y) => Ok(if matches!(op, First) { x } else { y }.clone()),
                _ => Err(Fault::Type),
            },
            EmptyString => match &**a {
                Item::Scalar(Value::Text(s)) => boolean(s.is_empty()),
                _ => Err(Fault::Type),
            },
            IsLeft | IsRight => match &**a {
                Item::Either(ok, _) => boolean(*ok == matches!(op, IsRight)),
                _ => Err(Fault::Type),
            },
            EitherMapList => {
                let Item::List(xs) = &*args[1] else {
                    return Err(Fault::Type);
                };
                self.charge(xs.len() * 8)?;
                let mut out = Vec::with_capacity(xs.len());
                for x in xs {
                    let item = self.apply(a.clone(), x.clone(), d)?;
                    match &*item {
                        Item::Either(false, _) => {
                            self.room += xs.len() * 8;
                            return Ok(item);
                        }
                        Item::Either(true, v) => out.push(v.clone()),
                        _ => return Err(Fault::Type),
                    }
                }
                let list = self.charged_value(Item::List(out), xs.len() * 8)?;
                V::new(Item::Either(true, list))
            }
            EitherMatch => {
                let Item::Either(ok, value) = &*args[2] else {
                    return Err(Fault::Type);
                };
                self.apply(args[usize::from(*ok)].clone(), value.clone(), d)
            }
            Map | Bind => {
                let (value, fun) = if matches!(op, Map) {
                    (&args[1], a)
                } else {
                    (a, &args[1])
                };
                let Item::Either(ok, x) = &**value else {
                    return Err(Fault::Type);
                };
                if !ok {
                    return Ok(value.clone());
                }
                let answer = self.apply(fun.clone(), x.clone(), d)?;
                if matches!(op, Map) {
                    V::new(Item::Either(true, answer))
                } else {
                    Ok(answer)
                }
            }
            Intersperse => {
                let Item::List(xs) = &*args[1] else {
                    return Err(Fault::Type);
                };
                let len = (2 * xs.len()).saturating_sub(1);
                self.charge(len * 8)?;
                let mut out = Vec::with_capacity(len);
                for x in xs {
                    if !out.is_empty() {
                        out.push(a.clone())
                    }
                    out.push(x.clone())
                }
                self.charged_value(Item::List(out), len * 8)
            }
            Cons => {
                let Item::List(xs) = &*args[1] else {
                    return Err(Fault::Type);
                };
                self.charge((xs.len() + 1) * 8)?;
                let mut out = Vec::with_capacity(xs.len() + 1);
                out.push(a.clone());
                out.extend_from_slice(xs);
                self.charged_value(Item::List(out), (xs.len() + 1) * 8)
            }
            Fold | FoldRight => {
                let Item::List(xs) = &*args[2] else {
                    return Err(Fault::Type);
                };
                let mut state = args[1].clone();
                let base = self.frames.len();
                for i in 0..xs.len() {
                    let (first, second) = if matches!(op, FoldRight) {
                        (xs[xs.len() - 1 - i].clone(), state)
                    } else {
                        (state, xs[i].clone())
                    };
                    let step = self.apply(a.clone(), first, d)?;
                    state = self.apply(step, second, d)?;
                    self.release_frames(base, &state);
                }
                Ok(state)
            }
        }
    }
    fn input(&mut self, x: &Value) -> Result<V> {
        self.input_with_previous(x, None)
    }
    fn input_with_previous(&mut self, x: &Value, previous: Option<&V>) -> Result<V> {
        self.spend(1)?;
        self.charge(32)?;
        let mut bytes = 32;
        let item = match x {
            Value::Map(entries) => {
                let mut index = BTreeMap::new();
                for (k, v) in entries {
                    let key = self.input(k)?;
                    let key = self.key(&key)?;
                    if index.last_key_value().is_some_and(|(last, _)| last >= &key) {
                        return Err(Fault::Type);
                    }
                    let mut nodes = 0;
                    let row = if let Some(Item::Index(old)) = previous.map(|v| &**v)
                        && let Some(prior) = old.get(&key)
                        && prior.matches_input(v, &mut nodes)
                    {
                        self.spend(nodes)?;
                        prior.clone()
                    } else {
                        self.input(v)?
                    };
                    index.insert(key, row);
                }
                Item::Index(index)
            }
            Value::Set(values) => {
                let mut index = BTreeMap::new();
                for v in values {
                    let value = self.input(v)?;
                    let key = self.key(&value)?;
                    if index.last_key_value().is_some_and(|(last, _)| last >= &key) {
                        return Err(Fault::Type);
                    }
                    index.insert(key, value);
                }
                Item::Set(index)
            }
            Value::Pair(a, b) => Item::Pair(self.input(a)?, self.input(b)?),
            Value::List(xs) => {
                bytes += 8 * xs.len();
                self.charge(8 * xs.len())?;
                Item::List(xs.iter().map(|v| self.input(v)).collect::<Result<_>>()?)
            }
            Value::Record(n, m) => {
                let storage = n.len() + m.len() * 96 + m.keys().map(String::len).sum::<usize>();
                bytes += storage;
                self.charge(storage)?;
                let prior = match previous.map(|v| &**v) {
                    Some(Item::Record(layout, values))
                        if layout.name == *n && layout.fields.iter().eq(m.keys()) => Some(values),
                    _ => None,
                };
                let fields = m.values().enumerate()
                    .map(|(i, v)| self.input_with_previous(v, prior.map(|xs| &xs[i])))
                    .collect::<Result<_>>()?;
                Item::Record(Layout::from_fields(n, m), fields)
            }
            Value::Union(n, k, v) => {
                bytes += n.len() + k.len();
                self.charge(n.len() + k.len())?;
                Item::Union(n.clone(), k.clone(), self.input(v)?)
            }
            Value::Right(v) | Value::Left(v) => {
                Item::Either(matches!(x, Value::Right(_)), self.input(v)?)
            }
            Value::Text(s) | Value::Bigint(s) | Value::Decimal(s) | Value::Binary(s) => {
                bytes += s.len();
                self.charge(s.len())?;
                Item::Scalar(x.clone())
            }
            Value::Optional(_) => return Err(Fault::Unsupported("optional".into())),
            _ => Item::Scalar(x.clone()),
        };
        self.charged_value(item, bytes)
    }
    fn output(&mut self, x: &V, depth: u32) -> Result<Value> {
        self.output_at(x, depth, depth)
    }
    fn output_at(&mut self, x: &V, depth: u32, maximum: u32) -> Result<Value> {
        self.spend(1)?;
        let d = depth.checked_sub(1).ok_or_else(|| {
            self.usage.limit = Some(Limit::ValueDepth);
            exhausted(Limit::ValueDepth, maximum.into())
        })?;
        self.charge(32)?;
        Ok(match &**x {
            Item::Index(index) => {
                self.charge(index.len() * std::mem::size_of::<(Value, Value)>())?;
                let mut entries = Vec::with_capacity(index.len());
                for (k, v) in index {
                    self.charge(k.cost())?;
                    entries.push((self.output_at(&k.value()?, d, maximum)?, self.output_at(v, d, maximum)?));
                }
                Value::Map(entries)
            }
            Item::Set(index) => {
                self.charge(index.len() * std::mem::size_of::<Value>())?;
                Value::Set(
                    index
                        .values()
                        .map(|v| self.output_at(v, d, maximum))
                        .collect::<Result<_>>()?,
                )
            }
            Item::Scalar(v) => {
                if let Value::Text(s) | Value::Bigint(s) | Value::Decimal(s) | Value::Binary(s) = v
                {
                    self.charge(s.len())?
                }
                v.clone()
            }
            Item::Pair(a, b) => {
                Value::Pair(
                    Box::new(self.output_at(a, d, maximum)?),
                    Box::new(self.output_at(b, d, maximum)?),
                )
            }
            Item::List(xs) => {
                self.charge(8 * xs.len())?;
                Value::List(
                    xs.iter()
                        .map(|v| self.output_at(v, d, maximum))
                        .collect::<Result<_>>()?,
                )
            }
            Item::Record(layout, m) => {
                self.charge(layout.name.len() + m.len() * 96)?;
                let fields = layout
                    .fields
                    .iter()
                    .zip(m)
                    .map(|(k, v)| {
                        self.charge(k.len())?;
                        Ok((k.clone(), self.output_at(v, d, maximum)?))
                    })
                    .collect::<Result<_>>()?;
                Value::Record(layout.name.clone(), fields)
            }
            Item::Union(n, k, v) => {
                self.charge(n.len() + k.len())?;
                Value::Union(n.clone(), k.clone(), Box::new(self.output_at(v, d, maximum)?))
            }
            Item::Either(ok, v) => {
                let b = Box::new(self.output_at(v, d, maximum)?);
                if *ok { Value::Right(b) } else { Value::Left(b) }
            }
            _ => return Err(Fault::Type),
        })
    }
}
