//! Offline, pure Hydra worker for one authenticated-by-caller bundle pin.
mod cpu;
mod lower;

#[cfg(test)]
mod tests {
    use super::*;
    use hydra_wire::{Definition, Expr as E};
    #[test]
    fn a_refusal_preserves_the_last_accepted_state() {
        let initial = E::Lit(V::Int64("3".into()));
        let get = E::Lambda("s".into(), Box::new(E::Ref("s".into())));
        let step = |body| E::Lambda("s".into(), Box::new(body));
        let terms = [
            ("start", "int64", initial),
            ("get", "int64 → int64", get),
            (
                "accept",
                "int64 → either<string,int64>",
                step(E::Right(Box::new(E::Lit(V::Int64("4".into()))))),
            ),
            (
                "refuse",
                "int64 → either<string,int64>",
                step(E::Left(Box::new(E::Lit(V::Text("held".into()))))),
            ),
        ]
        .into_iter()
        .map(|(k, sig, body)| {
            (
                k.into(),
                Definition {
                    signature: sig.into(),
                    body,
                },
            )
        })
        .collect();
        let b = Bundle {
            kernel: "0.18.2".into(),
            source: digest(b"state"),
            primitives: hydra_eval::MATH.into(),
            imports: Default::default(),
            types: Default::default(),
            terms,
        };
        let pin = b.id();
        let host = Host::prepare(b, &pin).unwrap();
        let mut state = host.state_start("start").unwrap();
        assert_eq!(
            host.state_step("accept", &mut state, &[]).unwrap(),
            (None, 0)
        );
        assert_eq!(
            host.state_step("refuse", &mut state, &[]).unwrap(),
            (Some(V::Text("held".into())), 0)
        );
        assert!(host.state_step("get", &mut state, &[]).is_err());
        let mut usage = hydra_eval::Usage::default();
        let args = vec![V::Unit; hydra_wire::MAX_CALLS];
        assert_eq!(
            host.measured_state_step("accept", &mut state, FoldInput::Call(&args), &mut usage),
            Err(Error::Limit)
        );
        assert_eq!(usage.limit, Some(hydra_eval::Limit::Arguments));
        assert!(usage.fuel_used > 0);
        assert_eq!(
            host.state_query("get", &state, &[]).unwrap().0,
            V::Int64("4".into())
        );
    }
    #[test]
    fn bounded_products_wrap_without_recursive_calls() {
        for base in [-3i64, 0, 10] {
            let scalar = cpu::Scalar::compile(&lower::product_ir(base)).unwrap();
            for n in [-1i64, 0, 1, 2, 5, 9, 32, 64, 1000] {
                assert_eq!(scalar.run(n), base.wrapping_pow(n.max(0) as u32));
            }
            assert_eq!(scalar.run(i64::MIN), 1);
            if base == 10 {
                assert_eq!(scalar.run(i64::MAX), 0);
            }
        }
    }
    #[test]
    fn unary_integer_kernel_is_checked_and_cached() {
        let mul = E::Ref("hydra.core.lib.math.mul".into());
        let product = E::Apply(Box::new(mul), Box::new(E::Ref("x".into())));
        let body = E::Apply(Box::new(product), Box::new(E::Lit(V::Int64("100".into()))));
        let term = Definition {
            signature: "int64 → int64".into(),
            body: E::Lambda("x".into(), Box::new(body)),
        };
        let b = Bundle {
            kernel: "0.18.2".into(),
            source: digest(b"example"),
            primitives: hydra_eval::MATH.into(),
            imports: [("hydra.core.lib.math".into(), hydra_eval::MATH.into())].into(),
            types: Default::default(),
            terms: [("scale".into(), term.clone()), ("second".into(), term)].into(),
        };
        let id = b.id();
        let mut cache = ScalarCache::default();
        let mut first = Host::prepare(b.clone(), &id).unwrap();
        first.warm_scalar_cached(&mut cache).unwrap();
        assert_eq!(first.builds(), 1);
        drop(first);
        let mut next = Host::prepare(b.clone(), &id).unwrap();
        next.warm_scalar_cached(&mut cache).unwrap();
        assert_eq!(next.builds(), 0);
        let mut changed = b.clone();
        let E::Lambda(_, body) = &mut changed.terms.get_mut("scale").unwrap().body else {
            panic!("expected unary scale");
        };
        let E::Apply(_, factor) = body.as_mut() else {
            panic!("expected product");
        };
        **factor = E::Lit(V::Int64("2".into()));
        let pin = changed.id();
        let mut changed = Host::prepare(changed, &pin).unwrap();
        changed.warm_scalar_cached(&mut cache).unwrap();
        assert_eq!(changed.builds(), 1);
        drop(cache);
        let args = [V::Int64("3".into())];
        assert_eq!(
            changed.run_warmed("scale", &args, MAX_FUEL),
            Ok((V::Int64("6".into()), 1))
        );
        assert_eq!(
            next.run_warmed("scale", &args, MAX_FUEL),
            Ok((V::Int64("300".into()), 1))
        );
        assert_eq!(next.run_warmed("scale", &args, 1), Err(Error::Limit));
        let mut host = Host::prepare(b, &id).unwrap();
        assert_eq!(
            host.run(Engine::Llvm, "scale", &[V::Int64("2".into())], 1),
            Err(Error::Limit)
        );
        assert_eq!(host.builds(), 0);
        for x in [0, 1, -32, i64::MIN, i64::MAX] {
            let a = [V::Int64(x.to_string())];
            let expected = host.run(Engine::Rust, "scale", &a, MAX_FUEL).unwrap();
            assert_eq!(host.run(Engine::Llvm, "scale", &a, MAX_FUEL), Ok(expected));
        }
        assert_eq!(host.builds(), 1);
        for n in ["2", "7"] {
            let args = [V::Int64(n.into())];
            let expected = host.run(Engine::Rust, "scale", &args, MAX_FUEL).unwrap();
            let (result, name, hits) = host.accelerated("scale", &args, MAX_FUEL).unwrap();
            assert_eq!((result, name.as_str(), hits), (expected, "scale", 1));
        }
        assert_eq!(host.builds(), 1);
        let args = [V::Int64("3".into())];
        host.run(Engine::Llvm, "second", &args, MAX_FUEL).unwrap();
        let (_, name, hits) = host.accelerated("scale", &args, MAX_FUEL).unwrap();
        assert_eq!((name.as_str(), hits), ("scale", 1));
    }
}

use cpu::Native;
pub use hydra_eval::{AdapterState, FoldInput, Usage};
use hydra_eval::{Fault, Kernels, Program, ScalarSlots};
use hydra_wire::{
    Admission, Bundle, Error, Gate, MAX_BYTES, MAX_FUEL, Op, Request, Value as V, digest,
};
use lower::Plan;
use serde_json::{Value as Json, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Rust,
    Llvm,
}
impl Engine {
    fn label(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Llvm => "llvm",
        }
    }
}
fn fault(e: Fault) -> Error {
    match e {
        Fault::Pin => Error::Digest,
        Fault::Limit | Fault::LimitExceeded(..) => Error::Limit,
        Fault::Type => Error::Value,
        Fault::Unsupported(_) => Error::Unsupported,
        Fault::Cycle => Error::Fault,
    }
}

use std::sync::Arc;

/// Shared only by hosts in one batch. Exact LLVM IR determines executable
/// identity. Each host still supplies its own checked binding and fuel cost.
#[derive(Default)]
pub struct ScalarCache(std::collections::BTreeMap<String, Arc<cpu::Scalar>>);

const MAX_KERNELS: usize = 64;
struct Binding {
    name: String,
    cost: u64,
    code: Arc<cpu::Scalar>,
}
struct Batch {
    slots: ScalarSlots,
    bindings: Vec<Binding>,
}

pub struct Host {
    program: Program,
    bundle: Bundle,
    compiled: Option<(String, Plan, Native)>,
    direct: Option<Binding>,
    batch: Option<Batch>,
    builds: usize,
}
impl Host {
    pub fn prepare(bundle: Bundle, expected: &str) -> Result<Self, Error> {
        let program = Program::prepare(&bundle, expected).map_err(fault)?;
        Ok(Self {
            program,
            bundle,
            compiled: None,
            direct: None,
            batch: None,
            builds: 0,
        })
    }
    pub fn builds(&self) -> usize {
        self.builds
    }

    pub fn measured_rust(&self, entry: &str, args: &[V]) -> (Result<V, Error>, hydra_eval::Usage) {
        let (result, usage) = self.program.measured(entry, args, MAX_FUEL);
        (result.map_err(fault), usage)
    }
    /// Require evidence of native execution inside a larger evaluated term.
    pub fn accelerated(
        &mut self,
        entry: &str,
        args: &[V],
        fuel: u64,
    ) -> Result<(V, String, usize), Error> {
        self.warm_scalar()?.ok_or(Error::Unsupported)?;
        let first = std::cell::Cell::new(None);
        let (out, hits) = self.dispatch(&first, |kernels| {
            self.program.run_with_kernels(entry, args, fuel, kernels)
        })?;
        let index = first.get().ok_or(Error::Unsupported)?;
        let batch = self.batch.as_ref().ok_or(Error::Fault)?;
        Ok((out, batch.bindings[index].name.clone(), hits))
    }

    /// The first prepared name is retained for compatibility. Use warmed_names
    /// for the whole set and accelerated for the first name actually executed.
    pub fn warm_scalar(&mut self) -> Result<Option<String>, Error> {
        self.warm_scalar_cached(&mut ScalarCache::default())
    }

    pub fn warmed_names(&self) -> impl Iterator<Item = &str> {
        self.batch
            .iter()
            .flat_map(|b| b.bindings.iter().map(|k| k.name.as_str()))
    }

    /// Bound the work sent to Clang. Prefer larger estimated interpreter
    /// costs when the bundle exceeds capacity. Ties follow stable name order.
    pub fn warm_scalar_cached(&mut self, cache: &mut ScalarCache) -> Result<Option<String>, Error> {
        if self.batch.is_none() {
            let mut candidates = Vec::new();
            for name in self.bundle.terms.keys() {
                if let Some((ir, cost)) = lower::scalar(&self.bundle, name) {
                    let rank = candidates.partition_point(|&(_, _, other)| other >= cost);
                    if rank < MAX_KERNELS {
                        candidates.insert(rank, (name, ir, cost));
                        candidates.truncate(MAX_KERNELS);
                    }
                }
            }
            let slots = self
                .program
                .scalar_slots(
                    candidates
                        .iter()
                        .map(|(name, _, cost)| (name.as_str(), *cost)),
                )
                .map_err(fault)?;
            // Deduplicate identical IR across bindings, including a previously
            // compiled direct entry. Publish only after every symbol resolves.
            let mut ready = std::collections::BTreeMap::new();
            let mut missing = std::collections::BTreeSet::new();
            for (name, ir, _) in &candidates {
                if let Some(code) = cache.0.get(ir).or_else(|| {
                    self.direct
                        .as_ref()
                        .filter(|d| d.name == **name)
                        .map(|d| &d.code)
                }) {
                    ready.insert(ir.as_str(), Arc::clone(code));
                } else {
                    missing.insert(ir.as_str());
                }
            }
            missing.retain(|ir| !ready.contains_key(ir));
            if !missing.is_empty() {
                let irs: Vec<_> = missing.into_iter().collect();
                let compiled = cpu::Scalar::compile_batch(&irs)?;
                self.builds += 1;
                for (ir, code) in irs.into_iter().zip(compiled) {
                    let code = Arc::new(code);
                    if cache.0.len() < MAX_KERNELS {
                        cache.0.insert(ir.to_owned(), Arc::clone(&code));
                    }
                    ready.insert(ir, code);
                }
            }
            let bindings = candidates
                .iter()
                .map(|(name, ir, cost)| Binding {
                    name: (*name).clone(),
                    cost: *cost,
                    code: Arc::clone(&ready[ir.as_str()]),
                })
                .collect();
            self.batch = Some(Batch { slots, bindings });
        }
        Ok(self.warmed_names().next().map(str::to_owned))
    }

    /// A valid input may take a branch that does not call the scalar.
    pub fn run_warmed(&self, entry: &str, args: &[V], fuel: u64) -> Result<(V, usize), Error> {
        self.warmed(|scalar| self.program.run_with_kernels(entry, args, fuel, scalar))
    }

    pub fn run_tables(&self, entry: &str, prefix: &[V], tables: &V) -> Result<(V, usize), Error> {
        self.warmed(|scalar| {
            self.program
                .run_tables_with_kernels(entry, prefix, tables, scalar)
        })
    }

    pub fn check_warmed(&self, entry: &str) -> Result<(bool, usize), Error> {
        self.warmed(|scalar| self.program.measured_pair_with_kernels(entry, scalar).0)
    }

    pub fn compare_pair(&self, entry: &str) -> Result<(bool, usize), Error> {
        self.warmed(|scalar| self.program.compare_pair_with_kernels(entry, scalar))
    }

    pub fn state_start(&self, entry: &str) -> Result<AdapterState, Error> {
        self.program.adapter_start(entry).map_err(fault)
    }

    /// Keep the accepted state inside Hydra. Only a refusal crosses the wire.
    pub fn state_step(
        &self,
        entry: &str,
        state: &mut AdapterState,
        args: &[V],
    ) -> Result<(Option<V>, usize), Error> {
        self.measured_state_step(entry, state, FoldInput::Call(args), &mut Usage::default())
    }

    pub fn measured_state_step(
        &self,
        entry: &str,
        state: &mut AdapterState,
        args: FoldInput<'_>,
        usage: &mut Usage,
    ) -> Result<(Option<V>, usize), Error> {
        let (result, hits) = self.warmed(|scalar| {
            self.program
                .measured_fold_with_kernels(entry, &[], state, args, scalar, usage)
        })?;
        match result {
            Ok(next) => {
                *state = next;
                Ok((None, hits))
            }
            Err(reason) => Ok((Some(reason), hits)),
        }
    }

    pub fn state_query(
        &self,
        entry: &str,
        state: &hydra_eval::AdapterState,
        args: &[V],
    ) -> Result<(V, usize), Error> {
        self.warmed(|scalar| {
            self.program
                .state_query_with_kernels(entry, state, args, scalar)
        })
    }

    fn warmed<T>(
        &self,
        eval: impl FnOnce(Option<Kernels<'_, &str>>) -> Result<T, Fault>,
    ) -> Result<(T, usize), Error> {
        self.dispatch(&std::cell::Cell::new(None), eval)
    }

    fn dispatch<T>(
        &self,
        first: &std::cell::Cell<Option<usize>>,
        eval: impl FnOnce(Option<Kernels<'_, &str>>) -> Result<T, Fault>,
    ) -> Result<(T, usize), Error> {
        let hits = std::cell::Cell::new(0usize);
        let result = if let Some(batch) = &self.batch {
            let run = |index: usize, n| {
                if hits.get() == 0 {
                    first.set(Some(index));
                }
                hits.set(hits.get() + 1);
                batch.bindings[index].code.run(n)
            };
            if batch.bindings.is_empty() {
                eval(None)
            } else {
                eval(Some(Kernels::Batch(&batch.slots, &run)))
            }
        } else if let Some(binding) = &self.direct {
            let run = |n| {
                hits.set(hits.get() + 1);
                binding.code.run(n)
            };
            eval(Some(Kernels::Single((&binding.name, binding.cost, &run))))
        } else {
            eval(None)
        };
        Ok((result.map_err(fault)?, hits.get()))
    }

    pub fn run(&mut self, engine: Engine, entry: &str, args: &[V], fuel: u64) -> Result<V, Error> {
        if fuel == 0 || fuel > MAX_FUEL {
            return Err(Error::Limit);
        }
        if engine == Engine::Rust {
            return self.program.run(entry, args, fuel).map_err(fault);
        }
        if let [v @ V::Int64(n)] = args {
            if !v.valid() {
                return Err(Error::Value);
            }
            let x = n.parse().map_err(|_| Error::Value)?;
            let warmed = self
                .batch
                .as_ref()
                .and_then(|b| b.bindings.iter().find(|k| k.name == entry));
            let binding = if let Some(ready) = warmed {
                ready
            } else {
                if self.direct.as_ref().is_none_or(|k| k.name != entry) {
                    let (ir, cost) =
                        lower::scalar(&self.bundle, entry).ok_or(Error::Unsupported)?;
                    if cost > fuel {
                        return Err(Error::Limit);
                    }
                    self.direct = Some(Binding {
                        name: entry.into(),
                        cost,
                        code: Arc::new(cpu::Scalar::compile(&ir)?),
                    });
                    self.builds += 1;
                }
                self.direct.as_ref().ok_or(Error::Fault)?
            };
            if binding.cost > fuel {
                return Err(Error::Limit);
            }
            return Ok(V::Int64(binding.code.run(x).to_string()));
        }
        let [V::Int32(seed), V::List(xs)] = args else {
            return Err(Error::Value);
        };
        // A cache can only serve this immutable program. Refuse bad inputs
        // and exhausted work budgets before invoking the local compiler.
        let hit = self
            .compiled
            .as_ref()
            .is_some_and(|(key, _, _)| key == entry);
        let plan = if hit {
            None
        } else {
            Some(Plan::lower(&self.bundle, entry).ok_or(Error::Unsupported)?)
        };
        let cost = plan
            .as_ref()
            .or_else(|| self.compiled.as_ref().map(|x| &x.1))
            .ok_or(Error::Fault)?
            .per_input;
        if xs.len() > MAX_BYTES / 4 || (xs.len() as u64) * cost + 1 > fuel {
            return Err(Error::Limit);
        }
        let values = xs
            .iter()
            .map(|x| match x {
                V::Int32(i) => Ok(*i),
                _ => Err(Error::Value),
            })
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(plan) = plan {
            let code = Native::compile(&plan)?;
            self.compiled = Some((entry.into(), plan, code));
            self.builds += 1;
        }
        let native = &self.compiled.as_ref().ok_or(Error::Fault)?.2;
        Ok(V::Right(Box::new(V::Int32(native.run(*seed, &values)))))
    }
}

#[derive(PartialEq)]
struct Scope {
    workspace: String,
    branch: String,
    revision: String,
    policy: String,
    target: String,
}
impl From<&Request> for Scope {
    fn from(r: &Request) -> Self {
        Self {
            workspace: r.workspace.clone(),
            branch: r.branch.clone(),
            revision: r.revision.clone(),
            policy: r.policy.clone(),
            target: r.target.clone(),
        }
    }
}

pub struct Worker {
    engine: Engine,
    gate: Gate,
    pin: String,
    active: Option<(Scope, u64, Host)>,
    last: Vec<u8>,
}
impl Worker {
    pub fn new(engine: Engine, generation: u64, pin: String) -> Self {
        Self {
            engine,
            gate: Gate::new(generation),
            pin,
            active: None,
            last: Vec::new(),
        }
    }
    pub fn receive(&mut self, frame: &[u8]) -> Result<Vec<u8>, Error> {
        let req = match self.gate.admit(frame)? {
            Admission::Replay => return Ok(self.last.clone()),
            Admission::Start(r) => r,
        };
        let sequence = req.sequence;
        let reply = match self.dispatch(*req) {
            Ok(data) => json!({"ok":data}),
            Err(error) => json!({"error":error}),
        };
        let mut response = json!({"engine":self.engine.label(),"sequence":sequence,"input_digest":digest(frame),"reply":reply});
        let mut bytes = serde_json::to_vec(&response).map_err(|_| Error::Fault)?;
        if bytes.len() > MAX_BYTES {
            response["reply"] = json!({"error":Error::TooLarge});
            bytes = serde_json::to_vec(&response).map_err(|_| Error::Fault)?;
        }
        self.last = bytes.clone();
        self.gate.finish(sequence)?;
        Ok(bytes)
    }
    fn dispatch(&mut self, r: Request) -> Result<Json, Error> {
        if r.bundle_id != self.pin {
            return Err(Error::Digest);
        }
        let scope = Scope::from(&r);
        if scope.target != std::env::consts::ARCH || scope.policy != "pure-v1" {
            return Err(Error::Unsupported);
        }
        match r.op {
            Op::Capabilities => Ok(
                json!({"max_calls":1,"target":std::env::consts::ARCH,"policy":"pure-v1","operations":["open","evaluateBatch","release"]}),
            ),
            Op::Open(bundle) => {
                if self.active.is_some() {
                    return Err(Error::Busy);
                }
                let host = Host::prepare(*bundle, &self.pin)?;
                self.active = Some((scope, r.sequence, host));
                Ok(json!({"handle":r.sequence}))
            }
            Op::EvaluateBatch {
                handle,
                calls,
                fuel,
            } => {
                let (s, h, host) = self.active.as_mut().ok_or(Error::Stale)?;
                if *s != scope || handle != *h {
                    return Err(Error::Stale);
                }
                let [call] = calls.as_slice() else {
                    return Err(Error::Unsupported);
                };
                if !call.facts.is_empty() {
                    return Err(Error::Unsupported);
                }
                let value = host.run(self.engine, &call.entry, &call.args, fuel)?;
                Ok(json!({"values":[value],"builds":host.builds()}))
            }
            Op::Release { handle } => {
                let (s, h, _) = self.active.as_ref().ok_or(Error::Stale)?;
                if *s != scope || handle != *h {
                    return Err(Error::Stale);
                }
                self.active = None;
                Ok(json!({"released":handle}))
            }
            _ => Err(Error::Unsupported),
        }
    }
}
