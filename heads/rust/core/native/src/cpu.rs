//! Local offline backend for bounded integer loops and scalar expressions.
use crate::lower::Plan;
use hydra_wire::Error;
use libloading::Library;
use std::{
    io::Write,
    process::{Command, Stdio},
    sync::Arc,
};

type Fold = unsafe extern "C" fn(i32, *const i32, u64) -> i32;
type Unary = unsafe extern "C" fn(i64) -> i64;
pub(crate) struct Scalar {
    _library: Arc<Library>,
    call: Unary,
}
impl Scalar {
    pub(crate) fn compile(ir: &str) -> Result<Self, Error> {
        Self::compile_batch(&[ir])?.pop().ok_or(Error::Fault)
    }
    /// Link once for the whole batch. Only numeric indices enter symbol names.
    pub(crate) fn compile_batch(expressions: &[&str]) -> Result<Vec<Self>, Error> {
        if expressions.is_empty() {
            return Ok(Vec::new());
        }
        let mut module = String::new();
        for (index, ir) in expressions.iter().enumerate() {
            module.push_str(&ir.replacen("@hydra_scalar(", &format!("@hydra_scalar_{index}("), 1));
            module.push('\n');
        }
        let library = Arc::new(Native::library(&module)?);
        (0..expressions.len())
            .map(|index| {
                let symbol = format!("hydra_scalar_{index}");
                // SAFETY: lower::scalar emits exactly i64(i64). Each handle keeps
                // the shared library alive and the generated code has no pointers.
                let call = unsafe {
                    *library
                        .get::<Unary>(symbol.as_bytes())
                        .map_err(|_| Error::Fault)?
                };
                Ok(Self {
                    _library: Arc::clone(&library),
                    call,
                })
            })
            .collect()
    }
    pub(crate) fn run(&self, x: i64) -> i64 {
        // SAFETY: fixed signature, all input and output bit patterns valid.
        unsafe { (self.call)(x) }
    }
}
pub(crate) struct Native {
    _library: Library,
    fold: Fold,
}
impl Native {
    pub(crate) fn compile(plan: &Plan) -> Result<Self, Error> {
        // No overflow flags. Each signed operation wraps at its own width.
        let ir = format!(
            "define i32 @hydra_project(i32 %seed, ptr readonly %src, i64 %len) {{
entry:
  %empty = icmp eq i64 %len, 0
  br i1 %empty, label %zero, label %loop
zero:
  ret i32 %seed
loop:
  %i = phi i64 [0, %entry], [%next, %loop]
  %state = phi i32 [%seed, %entry], [%result, %loop]
  %p = getelementptr i32, ptr %src, i64 %i
  %x = load i32, ptr %p, align 4
{}  %next = add i64 %i, 1
  %done = icmp eq i64 %next, %len
  br i1 %done, label %end, label %loop
end:
  ret i32 %result
}}",
            plan.code
        );
        let library = Self::library(&ir)?;
        // SAFETY: the C ABI above is fixed. The library owns the function
        // for as long as this object exists, and the address never escapes.
        let fold = unsafe {
            *library
                .get::<Fold>(b"hydra_project")
                .map_err(|_| Error::Fault)?
        };
        Ok(Self {
            _library: library,
            fold,
        })
    }
    fn library(ir: &str) -> Result<Library, Error> {
        // Dependency sources may be read-only. Keep compiler output private to
        // this invocation. Loading the library keeps its mapping alive on Unix.
        let scratch = tempfile::Builder::new()
            .prefix("hydra-llvm-")
            .tempdir()
            .map_err(|_| Error::Fault)?;
        let path = scratch.path();
        let lib = path.join(format!("code.{}", std::env::consts::DLL_EXTENSION));
        let mut child = Command::new("clang")
            .env("TMPDIR", path)
            .args([
                "-x",
                "ir",
                "-O3",
                "-fPIC",
                "-Wno-override-module",
                if cfg!(target_arch = "aarch64") {
                    "-mcpu=native"
                } else {
                    "-march=native"
                },
                if cfg!(target_os = "macos") {
                    "-dynamiclib"
                } else {
                    "-shared"
                },
                "-o",
            ])
            .arg(&lib)
            .arg("-")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|_| Error::Fault)?;
        let sent = child
            .stdin
            .take()
            .ok_or(Error::Fault)?
            .write_all(ir.as_bytes());
        let status = child.wait().map_err(|_| Error::Fault)?;
        if sent.is_err() || !status.success() {
            return Err(Error::Fault);
        }
        // SAFETY: trusted local compiler, new private build directory and
        // fixed instructions with numeric operands only, no user symbols.
        unsafe { Library::new(lib) }.map_err(|_| Error::Fault)
    }
    pub(crate) fn run(&self, seed: i32, values: &[i32]) -> i32 {
        // SAFETY: immutable aligned slice, one read per element, no
        // pointer retention and the empty branch returns before any load.
        unsafe { (self.fold)(seed, values.as_ptr(), values.len() as u64) }
    }
}
