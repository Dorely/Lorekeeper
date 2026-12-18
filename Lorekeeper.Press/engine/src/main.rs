use press_engine::{VERSION, job, model::Diagnostic};
use serde_json::{Value, json};

use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};

fn safe_file(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
    }
    if !meta.is_file() || meta.len() > limit {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

fn run(root: &Path) -> Result<Value, Diagnostic> {
    let failure = |_: io::Error| {
        Diagnostic::error(
            "PRESS_OUTPUT_FAILED",
            "Use a writable private job directory with no existing output.pdf.",
        )
    };
    if !fs::symlink_metadata(root).is_ok_and(|m| m.is_dir()) {
        return Err(Diagnostic::error(
            "PRESS_INPUT_FAILED",
            "Use a private, non-linked job root.",
        ));
    }
    let root = root
        .canonicalize()
        .map_err(|_| Diagnostic::error("PRESS_INPUT_FAILED", "Missing job root."))?;
    let cancel = || root.join("cancel.requested").exists();
    job::check_cancel(&cancel)?;
    let input = safe_file(&root.join("job.json"), job::MAX_INPUT).map_err(|_| {
        Diagnostic::error(
            "PRESS_INPUT_FAILED",
            "Expected a regular job.json of at most 8 MiB.",
        )
    })?;
    let job = job::parse(&input)?;
    let result = job.render(
        |name| safe_file(&root.join(name), job::MAX_RESOURCE),
        cancel,
    )?;
    let mut staging = tempfile::NamedTempFile::new_in(&root).map_err(failure)?;
    staging.write_all(&result.bytes).map_err(failure)?;
    staging.as_file().sync_all().map_err(failure)?;
    press_engine::inspect::validate_flow(staging.path(), &result)?;
    let digest = job::sha256(&result.bytes);
    job::check_cancel(&cancel)?;
    staging
        .persist_noclobber(root.join("output.pdf"))
        .map_err(|e| failure(e.error))?;
    Ok(json!({"engineVersion":VERSION,"file":"output.pdf","pages":result.pages,"sha256":digest}))
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [cmd, flag] if cmd == "describe" && flag == "--json" => Ok(
            json!({"engineVersion":VERSION,"jobVersion":1,"schema":serde_json::from_str::<Value>(include_str!("../job-v1.schema.json")).expect("embedded JSON schema")}),
        ),
        [cmd, flag, root] if cmd == "render" && flag == "--job-root" => run(Path::new(root)),
        _ => Err(Diagnostic::error(
            "PRESS_USAGE",
            "Use press describe --json or press render --job-root DIR.",
        )),
    };
    match result {
        Ok(value) => {
            println!("{value}");
            ExitCode::SUCCESS
        }
        Err(d) => {
            println!("{}", json!({"error":d}));
            ExitCode::from(2)
        }
    }
}
