mod trace;
use serde_json::Value;
use std::{
    env,
    fs::File,
    io::{Read, Write},
    process::ExitCode,
};

fn read(path: &str, cap: u64) -> Result<String, String> {
    let mut data = String::new();
    File::open(path)
        .map_err(|_| "cannot open input")?
        .take(cap + 1)
        .read_to_string(&mut data)
        .map_err(|_| "cannot read UTF-8")?;
    if data.len() as u64 > cap {
        return Err("input too large".into());
    }
    Ok(data)
}
fn run(a: &[String]) -> Result<u8, String> {
    let help = "usage: oathfern SESSION.jsonl RULES.json [--html | --check LINE]";
    if a == ["--help"] {
        println!("{help}");
        return Ok(0);
    }
    let (mode, check) = match a {
        [_, _] => ("json", None),
        [_, _, s] if s == "--html" => ("html", None),
        [_, _, s, n] if s == "--check" => ("check", Some(n.parse::<usize>().map_err(|_| help)?)),
        _ => return Err(help.into()),
    };
    let report = trace::replay(&read(&a[0], 32 * 1024 * 1024)?, &read(&a[1], 65536)?)?;
    let mut status = 0;
    let text = match mode {
        "html" => include_str!("page.html").replacen(
            "@@DATA@@",
            &report.to_string().replace('<', "\\u003c"),
            1,
        ),
        "check" => {
            let i = check.unwrap().checked_sub(2).ok_or("unknown line")?;
            let row = report["rows"].get(i).ok_or("unknown line")?;
            if row["hits"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s[0] != Value::from("user"))
            {
                status = 1
            }
            serde_json::json!({"rules":report["rules"],"row":row,"pass":status==0}).to_string()
        }
        _ => report.to_string(),
    };
    writeln!(std::io::stdout().lock(), "{}", text.trim_end()).map_err(|_| "cannot write output")?;
    Ok(status)
}

fn main() -> ExitCode {
    match run(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(status) => ExitCode::from(status),
        Err(err) => {
            eprintln!("oathfern: {err}");
            ExitCode::from(2)
        }
    }
}
