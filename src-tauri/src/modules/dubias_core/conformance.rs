use super::*;
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

#[test]
fn challenges_and_longest_run() {
    let challenges = generate_challenges(3);
    assert_eq!(challenges.len(), 3);
    for (i, c) in challenges.iter().enumerate() {
        assert!((292..=332).contains(&c.expected_count));
        assert!(c.prompt.contains(&c.expected_count.to_string()));
        assert!(!challenges[..i]
            .iter()
            .any(|other| other.expected_count == c.expected_count));
    }
    assert_eq!(parse_numbers("1 2 x 0003, 356 0 355 -7"), [3, 355, 7]);
    assert_eq!(minimum_numbers(150), 83);
    assert_eq!(normalize_model("Org/Vendor/MODEL:tag"), "model");
}

fn compare(a: &Value, b: &Value, max: &mut f64) {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len());
            for (u, v) in x.iter().zip(y) {
                compare(u, v, max);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(x.len(), y.len());
            for (k, v) in x {
                compare(v, &y[k], max);
            }
        }
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            *max = max.max((x - y).abs());
            assert!(
                (x - y).abs() <= 1e-9 * 1f64.max(x.abs()).max(y.abs()),
                "{x} vs {y}"
            );
        }
        _ => assert_eq!(a, b),
    }
}

#[test]
#[ignore = "requires DUBIAS_REF and DUBIAS_DATA"]
fn official_analysis() {
    let dir = PathBuf::from(std::env::var_os("DUBIAS_REF").unwrap()).join("sdk/conformance");
    let data = PathBuf::from(std::env::var_os("DUBIAS_DATA").unwrap());
    let fixture =
        |file: &str| serde_json::from_slice::<Value>(&fs::read(dir.join(file)).unwrap()).unwrap();
    assert_eq!(
        fs::read(dir.join("templates.json")).unwrap(),
        include_bytes!("templates.json")
    );
    let parse = fixture("parse.json");
    for case in parse.as_array().unwrap() {
        assert_eq!(
            json!(parse_numbers(case["text"].as_str().unwrap())),
            case["numbers"]
        );
    }
    let detector = Detector::from_bytes(
        &fs::read(data.join("bundle.json")).unwrap(),
        &fs::read(data.join("shared_detector.bin")).unwrap(),
    )
    .unwrap();
    let cases = fixture("analyze.json");
    assert_eq!(detector.built_at(), cases["data"]["built_at"]);
    let mut max = 0.;
    for case in cases["cases"].as_array().unwrap() {
        let outputs: Vec<Output> = serde_json::from_value(case["outputs"].clone()).unwrap();
        let result = detector.analyze(&outputs, case["strict"].as_bool().unwrap_or_default());
        compare(&case["expected"], &json!(result), &mut max);
    }
    println!(
        "templates=identical parse={} analyze={} max_abs={max:e} models={} samples={}",
        parse.as_array().unwrap().len(),
        cases["cases"].as_array().unwrap().len(),
        detector.model_count(),
        detector.sample_count()
    );
}
