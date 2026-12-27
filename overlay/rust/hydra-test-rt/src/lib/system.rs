use hydra_kernel::hydra::core::{
    error::system::SystemError, file::FilePath, system::*, time::Timespec,
};
use hydra_rt::{Effect, Either, Fun, List, Map, Str};
use std::{
    io::{self, Write},
    time::SystemTime,
};
fn other(e: io::Error) -> SystemError {
    SystemError::Other(e.to_string().into())
}
pub(super) fn timestamp(t: SystemTime) -> Timespec {
    let d = t.duration_since(SystemTime::UNIX_EPOCH).unwrap();
    Timespec {
        seconds: d.as_secs() as i64,
        nanoseconds: d.subsec_nanos(),
    }
}
pub fn get_time() -> Effect<Timespec> {
    Fun::new(|()| timestamp(SystemTime::now()))
}
pub fn get_environment() -> Effect<Map<EnvironmentVariable, Str>> {
    Fun::new(|()| {
        std::env::vars()
            .map(|(k, v)| (EnvironmentVariable(k.into()), v.into()))
            .collect::<std::collections::BTreeMap<_, _>>()
            .into()
    })
}
pub fn get_environment_variable(k: EnvironmentVariable) -> Effect<Option<Str>> {
    Fun::new(move |()| std::env::var(k.0.as_str()).ok().map(Str::from))
}
pub fn get_working_directory() -> Effect<Either<SystemError, FilePath>> {
    Fun::new(|()| {
        std::env::current_dir()
            .map(|p| FilePath(p.to_string_lossy().as_ref().into()))
            .map_err(other)
            .into()
    })
}
pub fn write_stdout(b: List<u8>) -> Effect<Either<SystemError, ()>> {
    Fun::new(move |()| {
        io::stdout()
            .write_all(&b.iter().copied().collect::<Vec<_>>())
            .map_err(other)
            .into()
    })
}
pub fn write_stderr(b: List<u8>) -> Effect<Either<SystemError, ()>> {
    Fun::new(move |()| {
        io::stderr()
            .write_all(&b.iter().copied().collect::<Vec<_>>())
            .map_err(other)
            .into()
    })
}
pub fn execute(c: Command) -> Effect<Either<SystemError, ProcessResult>> {
    Fun::new(move |()| {
        let program = c.program.0.as_str();
        match program {
            "/bin/echo" | "/bin/ls" | "/bin/pwd" | "/bin/sleep" | "/usr/bin/env"
            | "/usr/bin/false" | "/usr/bin/printf" | "/usr/bin/true" => (),
            _ if !std::path::Path::new(program).exists() => {
                return Either::Left(SystemError::CommandNotFound(c.program.clone()))
            }
            _ => panic!("unreviewed test command {program}"),
        }
        let mut cmd = std::process::Command::new(program);
        cmd.args(c.arguments.iter().map(|s| s.as_str()));
        if let Some(d) = &c.working_directory {
            cmd.current_dir(d.0.as_str());
        }
        if let Some(vars) = &c.environment {
            cmd.env_clear()
                .envs(vars.iter().map(|(k, v)| (k.0.as_str(), v.as_str())));
        }
        cmd.output()
            .map(|o| ProcessResult {
                exit_code: StatusCode(o.status.code().unwrap_or(-1)),
                stdout: hydra_rt::list(o.stdout),
                stderr: hydra_rt::list(o.stderr),
            })
            .map_err(other)
            .into()
    })
}
