//! Portable data only. The coordinator owns publication, worker leases and cached replies.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
pub mod graph;

pub const SCHEMA: &str = "forge.checked.1";
pub const CODEC: &str = "forge.json.1";
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_CALLS: usize = 1024;
pub const MAX_FUEL: u64 = 10_000_000;

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn hash_valid(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
}
fn decimal(s: &str) -> bool {
    if s == "0" {
        return true;
    }
    let n = s.strip_prefix('-').unwrap_or(s);
    !n.is_empty() && !n.starts_with('0') && n.bytes().all(|c| c.is_ascii_digit())
}

// A unique padded RFC 4648 spelling lets binary travel without another allocation
// to decode and re-encode the bytes each time a literal crosses a boundary.
fn canonical_base64(s: &str) -> bool {
    let data = s.trim_end_matches('=');
    if !s.len().is_multiple_of(4)
        || !data
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/'))
    {
        return false;
    }
    match s.len() - data.len() {
        0 => true,
        1 => data.ends_with(|c| "AEIMQUYcgkosw048".contains(c)),
        2 => data.ends_with(|c| "AQgw".contains(c)),
        _ => false,
    }
}

/// Finite binary64, with a single zero and a round-tripping decimal wire form.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Float64(f64);
impl Float64 {
    pub fn new(n: f64) -> Option<Self> {
        n.is_finite()
            .then_some(Self(if n == 0.0 { 0.0 } else { n }))
    }
    pub fn get(self) -> f64 {
        self.0
    }
}
impl Eq for Float64 {}
impl Ord for Float64 {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}
impl PartialOrd for Float64 {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl TryFrom<String> for Float64 {
    type Error = &'static str;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
            .ok()
            .and_then(Self::new)
            .ok_or("invalid finite float64")
    }
}
impl From<Float64> for String {
    fn from(n: Float64) -> String {
        n.get().to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Value {
    Unit,
    Bool(bool),
    Text(String),
    Int32(i32),
    Int64(String),
    Bigint(String),
    Float64(Float64),
    Decimal(String),
    Binary(String),
    Pair(Box<Value>, Box<Value>),
    List(Vec<Value>),
    /// Entries in ascending Hydra key order, with no repeated key.
    Map(Vec<(Value, Value)>),
    /// Distinct elements in ascending Hydra order.
    Set(Vec<Value>),
    Optional(Option<Box<Value>>),
    Record(String, BTreeMap<String, Value>),
    Union(String, String, Box<Value>),
    Left(Box<Value>),
    Right(Box<Value>),
}
impl Value {
    pub fn valid(&self) -> bool {
        match self {
            Self::Int64(s) => decimal(s) && s.parse::<i64>().is_ok(),
            Self::Bigint(s) => decimal(s),
            Self::Binary(s) => canonical_base64(s),
            Self::Decimal(s) => match s.split_once('.') {
                None => decimal(s),
                Some((whole, fraction)) => {
                    (whole == "-0" || decimal(whole))
                        && !fraction.is_empty()
                        && !fraction.ends_with('0')
                        && fraction.bytes().all(|b| b.is_ascii_digit())
                }
            },
            Self::Pair(a, b) => a.valid() && b.valid(),
            Self::List(xs) | Self::Set(xs) => xs.iter().all(Self::valid),
            Self::Map(xs) => xs.iter().all(|(k, v)| k.valid() && v.valid()),
            Self::Optional(Some(x)) | Self::Left(x) | Self::Right(x) => x.valid(),
            Self::Record(name, fields) => {
                !name.is_empty() && fields.iter().all(|(k, x)| !k.is_empty() && x.valid())
            }
            Self::Union(name, arm, x) => !name.is_empty() && !arm.is_empty() && x.valid(),
            _ => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Expr {
    Lit(Value),
    Ref(String),
    Lambda(String, Box<Expr>),
    Apply(Box<Expr>, Box<Expr>),
    Let(BTreeMap<String, Expr>, Box<Expr>),
    Pair(Box<Expr>, Box<Expr>),
    List(Vec<Expr>),
    Record(String, BTreeMap<String, Expr>),
    Project(String, String),
    Inject(String, String, Box<Expr>),
    Cases(String, BTreeMap<String, Expr>),
    CasesWithDefault(String, BTreeMap<String, Expr>, Box<Expr>),
    Left(Box<Expr>),
    Right(Box<Expr>),
}
impl Expr {
    fn valid(&self) -> bool {
        match self {
            Self::Lit(v) => v.valid(),
            Self::Ref(s) => !s.is_empty(),
            Self::Lambda(a, b) => !a.is_empty() && b.valid(),
            Self::Left(x) | Self::Right(x) => x.valid(),
            Self::Apply(a, b) | Self::Pair(a, b) => a.valid() && b.valid(),
            Self::Let(bindings, x) => {
                bindings.iter().all(|(k, v)| !k.is_empty() && v.valid()) && x.valid()
            }
            Self::List(xs) => xs.iter().all(Self::valid),
            Self::Record(n, m) | Self::Cases(n, m) => {
                !n.is_empty() && m.iter().all(|(k, v)| !k.is_empty() && v.valid())
            }
            Self::CasesWithDefault(n, m, fallback) => {
                !n.is_empty()
                    && fallback.valid()
                    && m.iter().all(|(k, v)| !k.is_empty() && v.valid())
            }
            Self::Project(n, k) => !n.is_empty() && !k.is_empty(),
            Self::Inject(n, k, v) => !n.is_empty() && !k.is_empty() && v.valid(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub signature: String,
    pub body: Expr,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    pub kernel: String,
    pub primitives: String,
    pub source: String,
    pub imports: BTreeMap<String, String>,
    pub types: BTreeMap<String, String>,
    pub terms: BTreeMap<String, Definition>,
}
impl Bundle {
    pub fn id(&self) -> String {
        digest(&serde_json::to_vec(self).expect("serializable data"))
    }
    pub fn verify(&self, expected: &str) -> Result<(), Error> {
        if self.kernel.is_empty()
            || !hash_valid(&self.primitives)
            || !hash_valid(&self.source)
            || self
                .imports
                .iter()
                .any(|(k, v)| k.is_empty() || !hash_valid(v))
            || self.id() != expected
        {
            return Err(Error::Digest);
        }
        if self
            .terms
            .iter()
            .any(|(name, d)| name.is_empty() || d.signature.is_empty() || !d.body.valid())
            || self.types.iter().any(|(k, v)| k.is_empty() || v.is_empty())
        {
            return Err(Error::Value);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub entry: String,
    pub args: Vec<Value>,
    pub facts: Vec<Value>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Op {
    Capabilities,
    Open(Box<Bundle>),
    Prepare {
        handle: u64,
        changes: BTreeMap<String, Definition>,
        imports: BTreeMap<String, String>,
    },
    EvaluateBatch {
        handle: u64,
        calls: Vec<Call>,
        fuel: u64,
    },
    PrintModule {
        handle: u64,
        module: String,
        printer: String,
    },
    Accept {
        candidate: String,
        commit: String,
    },
    Discard {
        candidate: String,
    },
    Release {
        handle: u64,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: u32,
    pub schema: String,
    pub codec: String,
    pub generation: u64,
    pub sequence: u64,
    pub workspace: String,
    pub branch: String,
    pub revision: String,
    pub target: String,
    pub policy: String,
    pub bundle_id: String,
    pub op: Op,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Error {
    Schema,
    Stale,
    Digest,
    Value,
    Limit,
    Malformed,
    TooLarge,
    ChangedRetry,
    Busy,
    Sequence,
    Unsupported,
    Fault,
    Cancelled,
    Timeout,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Returned(Value),
    Refused(Value),
    Failed(Error),
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replay {
    pub request: Request,
    pub input_digest: String,
    pub engine: String,
    pub outcomes: Vec<Outcome>,
}
impl Replay {
    pub fn verify(&self) -> Result<(), Error> {
        let frame = encode(&self.request)?;
        let req = decode(&frame)?;
        if self.input_digest != digest(&frame) {
            return Err(Error::Digest);
        }
        let Op::EvaluateBatch { calls, .. } = req.op else {
            return Err(Error::Malformed);
        };
        if self.engine.is_empty() || calls.len() != self.outcomes.len() {
            return Err(Error::Malformed);
        }
        for x in &self.outcomes {
            match x {
                Outcome::Returned(v) | Outcome::Refused(v) if !v.valid() => {
                    return Err(Error::Value);
                }
                _ => (),
            }
        }
        Ok(())
    }
}
pub fn encode(r: &Request) -> Result<Vec<u8>, Error> {
    let json = serde_json::to_vec(r).map_err(|_| Error::Malformed)?;
    if json.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    let mut frame = (json.len() as u32).to_be_bytes().to_vec();
    frame.extend(json);
    Ok(frame)
}
pub fn decode(frame: &[u8]) -> Result<Request, Error> {
    let header = frame.get(..4).ok_or(Error::Malformed)?;
    let len = u32::from_be_bytes(header.try_into().unwrap()) as usize;
    if len > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    if frame.len() != len + 4 {
        return Err(Error::Malformed);
    }
    let r: Request = serde_json::from_slice(&frame[4..]).map_err(|_| Error::Malformed)?;
    if r.version != 1 || r.schema != SCHEMA || r.codec != CODEC {
        return Err(Error::Schema);
    }
    // This also rejects duplicated map keys and ambiguous spellings of replay inputs.
    if encode(&r)? != frame {
        return Err(Error::Malformed);
    }
    if r.sequence == 0
        || r.generation == 0
        || [&r.workspace, &r.branch, &r.revision, &r.target, &r.policy]
            .iter()
            .any(|s| s.is_empty())
    {
        return Err(Error::Malformed);
    }
    if !hash_valid(&r.bundle_id) {
        return Err(Error::Digest);
    }
    match &r.op {
        Op::Open(b) => b.verify(&r.bundle_id)?,
        Op::EvaluateBatch { calls, fuel, .. } => {
            if calls.is_empty() || calls.len() > MAX_CALLS || !(1..=MAX_FUEL).contains(fuel) {
                return Err(Error::Limit);
            }
            if calls
                .iter()
                .any(|c| c.entry.is_empty() || !c.args.iter().chain(&c.facts).all(Value::valid))
            {
                return Err(Error::Value);
            }
        }
        Op::Prepare {
            changes, imports, ..
        } => {
            if imports.values().any(|i| !hash_valid(i)) {
                return Err(Error::Digest);
            }
            if changes.is_empty()
                || changes
                    .iter()
                    .any(|(k, v)| k.is_empty() || v.signature.is_empty() || !v.body.valid())
            {
                return Err(Error::Value);
            }
        }
        Op::Accept { candidate, commit } if candidate.is_empty() || commit.is_empty() => {
            return Err(Error::Malformed);
        }
        Op::Discard { candidate } if candidate.is_empty() => return Err(Error::Malformed),
        Op::PrintModule {
            module, printer, ..
        } if module.is_empty() || printer.is_empty() => return Err(Error::Malformed),
        _ => (),
    }
    Ok(r)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Admission {
    Start(Box<Request>),
    Replay,
}
pub struct Gate {
    generation: u64,
    last: u64,
    digest: String,
    busy: bool,
}
impl Gate {
    pub fn new(generation: u64) -> Self {
        Self {
            generation,
            last: 0,
            digest: String::new(),
            busy: false,
        }
    }
    pub fn admit(&mut self, frame: &[u8]) -> Result<Admission, Error> {
        let req = decode(frame)?;
        if req.generation != self.generation {
            return Err(Error::Stale);
        }
        if req.sequence == self.last {
            if digest(frame) != self.digest {
                return Err(Error::ChangedRetry);
            }
            if self.busy {
                return Err(Error::Busy);
            }
            return Ok(Admission::Replay);
        }
        if self.busy {
            return Err(Error::Busy);
        }
        if self.last.checked_add(1) != Some(req.sequence) {
            return Err(Error::Sequence);
        }
        self.digest = digest(frame);
        self.last = req.sequence;
        self.busy = true;
        Ok(Admission::Start(Box::new(req)))
    }
    pub fn finish(&mut self, sequence: u64) -> Result<(), Error> {
        if !self.busy || sequence != self.last {
            return Err(Error::Sequence);
        }
        self.busy = false;
        Ok(())
    }
}
