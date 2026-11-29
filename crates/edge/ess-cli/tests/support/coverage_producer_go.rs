use super::{check_report, command, files, fixtures, hash, list, text, transport, write_json};
use ess_conformance::coverage::AdmittedInput;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Writes `input`'s generated Go package with the fixture target into `directory`, and its
/// `generated-source-manifest.json`; returns the manifest's text, which names the test binary the
/// directory builds.
fn prepare(directory: &Path, input: &AdmittedInput) -> String {
    transport(directory, input);
    for artifact in ess_conformance::go::emit_input(input).unwrap() {
        let path = directory.join(artifact.path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, artifact.contents).unwrap();
    }
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go-billing/target.go"),
        directory.join("target.go"),
    )
    .unwrap();
    fs::copy(
        fixtures().join("producer_test.go"),
        directory.join("producer_test.go"),
    )
    .unwrap();
    fs::copy(
        fixtures().join("fixture_clock.go"),
        directory.join("essconform/fixture_clock.go"),
    )
    .unwrap();
    fs::write(directory.join("go.mod"), "module essbilling\n\ngo 1.24\n").unwrap();
    let sources: BTreeMap<_, _> = files(directory)
        .iter()
        .map(|path| {
            (
                path.strip_prefix(directory)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                hash(path),
            )
        })
        .collect();
    let manifest = json!(sources);
    write_json(&directory.join("generated-source-manifest.json"), &manifest);
    manifest.to_string()
}

/// Builds the test binary of each prepared directory: once for each set of generated sources, in
/// the first directory that holds it, side by side, then copied into every other directory with
/// the same sources (the organization rule `Tests stay fast`: 15 Go exports hold 9 source sets).
/// A copy's `go-build.copied.json` names the directory whose `go build` receipt made it.
fn build(prepared: &[(PathBuf, String)]) -> Vec<PathBuf> {
    let mut first: BTreeMap<&str, &Path> = BTreeMap::new();
    for (directory, sources) in prepared {
        first.entry(sources.as_str()).or_insert(directory.as_path());
    }
    std::thread::scope(|scope| {
        let builds: Vec<_> = first
            .values()
            .map(|directory| {
                scope.spawn(move || {
                    let binary = directory.join("producer.test");
                    let output = command(
                        directory,
                        "go-build",
                        Command::new("go")
                            .args(["test", "-c", "-o"])
                            .arg(&binary)
                            .arg(".")
                            .current_dir(directory),
                    );
                    assert!(output.status.success(), "{output:?}");
                })
            })
            .collect();
        for handle in builds {
            handle
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        }
    });
    prepared
        .iter()
        .map(|(directory, sources)| {
            let built = first[sources.as_str()];
            let binary = directory.join("producer.test");
            if built != directory.as_path() {
                fs::copy(built.join("producer.test"), &binary).unwrap();
                write_json(
                    &directory.join("go-build.copied.json"),
                    &json!({"built_in": built, "generated_source_manifest": "generated-source-manifest.json"}),
                );
            }
            fs::write(directory.join("producer.test.sha256"), hash(&binary) + "\n").unwrap();
            binary
        })
        .collect()
}
fn configured(directory: &Path, binary: &Path, instance: &Value) -> Command {
    let mut command = Command::new(binary);
    command
        .args(["-test.v", "-test.count=1"])
        .current_dir(directory)
        .env_remove("ESS_CONFORMANCE_ALLOW_INCOMPLETE")
        .env_remove("ESS_CONFORMANCE_STRICT")
        .env_remove("ESS_REPORT_FORMAT")
        .env_remove("ESS_REPORT_OUT")
        .env("ESS_REPORT_FORMAT", "2")
        .env("ESS_REPORT_OUT", directory.join("report.json"))
        .env("ESS_FIXTURE_CALLBACKS", directory.join("callbacks.jsonl"))
        .env("ESS_FIXTURE_CLOCK_LOG", directory.join("clock.jsonl"))
        .env("ESS_FIXTURE_CLOCK", instance["clock"].to_string())
        .env("ESS_FIXTURE_MODE", text(&instance["target_mode"]))
        .env(
            "ESS_FIXTURE_TARGET",
            if instance["target"] == "single_scenario_controls" {
                "control"
            } else {
                "billing"
            },
        );
    if instance["strict"] == true {
        command.env("ESS_CONFORMANCE_STRICT", "1");
    }
    command
}
fn callbacks(directory: &Path, expected: &Value) {
    let path = directory.join("callbacks.jsonl");
    let original = if path.exists() {
        fs::read_to_string(path).unwrap()
    } else {
        String::new()
    };
    let values: Vec<Value> = original
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    for method in [
        "target_factory",
        "identity",
        "begin",
        "execute_command",
        "end",
    ] {
        assert_eq!(
            json!(values
                .iter()
                .filter(|call| call["method"] == method)
                .count()),
            expected[method],
            "{}/{method}",
            directory.display()
        );
    }
}
pub(super) fn export(directory: &Path, plan: &Value, structures: &BTreeMap<String, AdmittedInput>) {
    let instances: Vec<&Value> = list(&plan["requested_report_instances"])
        .iter()
        .filter(|i| i["producer_profile"] == "go-scenario-status/2")
        .collect();
    let prepared: Vec<(PathBuf, String)> = instances
        .iter()
        .map(|instance| {
            let input = &structures[text(&instance["structure"])];
            let out = directory.join(text(&instance["id"]));
            fs::create_dir_all(&out).unwrap();
            let sources = prepare(&out, input);
            (out, sources)
        })
        .collect();
    let binaries = build(&prepared);
    // Each export is a process of its own over a directory of its own: they run side by side.
    std::thread::scope(|scope| {
        let runs: Vec<_> = instances
            .iter()
            .zip(&prepared)
            .zip(&binaries)
            .map(|((instance, (out, _)), binary)| {
                scope.spawn(move || {
                    let input = &structures[text(&instance["structure"])];
                    run_export(instance, input, out, binary);
                })
            })
            .collect();
        for handle in runs {
            handle
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        }
    });
    assert_eq!(instances.len(), 15);
    println!("actual Go producer exports: {}", instances.len());
}

fn run_export(instance: &Value, input: &AdmittedInput, out: &Path, binary: &Path) {
    let output = command(out, "go-run", &mut configured(out, binary, instance));
    assert_eq!(
        output.status.code().map(i64::from),
        instance["expected_diagnostic_producer_exit"].as_i64(),
        "{}: {output:?}",
        instance["id"]
    );
    callbacks(out, &instance["callbacks"]);
    let clock = instance["clock"].as_u64().unwrap();
    assert_eq!(
        fs::read_to_string(out.join("clock.jsonl")).unwrap(),
        format!("{clock}\n")
    );
    let original = fs::read_to_string(out.join("report.json")).unwrap();
    check_report(instance, &original, input, clock);
    write_json(
        &out.join("fixture.json"),
        &json!({
            "id":instance["id"],"structure":instance["structure"],"producer_profile":instance["producer_profile"],
            "report":"report.json","suite":"suite.json","input":"input.json","transport":"transport.json",
            "callbacks":"callbacks.jsonl","clock_transcript":"clock.jsonl",
            "independent_expected":instance,"independent_completed_at":clock,
            "diagnostic_producer_exit":output.status.code(),
            "source_manifest":"../source-manifest.json","producer_receipt":"../producer.json",
            "generated_source_manifest":"generated-source-manifest.json","binary_sha256":hash(binary),
            "command_receipt":"go-run.receipt.json"
        }),
    );
    println!(
        "{}: actual Go process {:?}",
        instance["id"],
        output.status.code()
    );
}

/// The Go refusal controls' test binaries, built as [`export`] builds its own: one per directory.
pub(super) fn binaries(controls: &[(PathBuf, &AdmittedInput)]) -> Vec<PathBuf> {
    let prepared: Vec<(PathBuf, String)> = controls
        .iter()
        .map(|(out, input)| (out.clone(), prepare(out, input)))
        .collect();
    build(&prepared)
}

pub(super) fn refuse(out: &Path, binary: &Path, control: &Value) {
    let mut instance = json!({"clock":0,"target_mode":"passed","target":"single_scenario_controls","strict":false});
    if control.get("clock").is_some() {
        instance["clock"] = control["clock"].clone();
    }
    let mut invocation = configured(out, binary, &instance);
    invocation.env("ESS_CONFORMANCE_ALLOW_INCOMPLETE", "1");
    match text(&control["id"]) {
        "R01-go-host-filter" => {
            invocation.arg("-test.run=^TestConformance$/^does-not-match$");
        }
        "R02-go-negative-clock" => {}
        "R03-go-suite5-report1-no-destination" => {
            invocation
                .env("ESS_REPORT_FORMAT", "1")
                .env_remove("ESS_REPORT_OUT");
        }
        _ => panic!("unrecognized independent refusal control"),
    }
    let output = command(out, "go-run", &mut invocation);
    assert!(!output.status.success(), "{output:?}");
    callbacks(out, &control["callbacks"]);
    assert!(!out.join("report.json").exists());
    if control["id"] == "R02-go-negative-clock" {
        assert_eq!(fs::read_to_string(out.join("clock.jsonl")).unwrap(), "-1\n");
    }
    write_json(
        &out.join("fixture.json"),
        &json!({
            "independent_expected":control,"report_expected":false,"command_receipt":"go-run.receipt.json",
            "callbacks":"callbacks.jsonl","producer_receipt":"../producer.json","transport":"transport.json",
            "binary_sha256":hash(binary),"generated_source_manifest":"generated-source-manifest.json"
        }),
    );
}
