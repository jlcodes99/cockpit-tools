# CodeQL follow-up: invalid-URL builder fixture

The first connection-recovery commit is `56c1588531b08dd3058819310bad09fd23d2c580`. Its complete six-platform Build Matrix and both CodeQL analysis jobs succeeded. However, the separate CodeQL result check reported one high alert at `diagnostics.rs:736`: “Failure to use HTTPS URLs.” Analysis-job success must not be confused with the result check having no alerts.

The flagged expression was inside `#[cfg(test)] connection_metadata_tests`, in `connection_metadata_builder_is_typed_and_untrusted_fields_are_rejected`. It deliberately built an invalid IPv6 URL and called only `.build().unwrap_err()`, with no `.send()`. The test verifies builder classification and that a synthetic secret is absent from the typed metadata. It was not a production HTTP connection.

The follow-up changes only the invalid URL prefix from HTTP to HTTPS. The invalid bracket syntax, synthetic secret, builder assertion, and redaction/unknown-field assertions remain unchanged. No suppression, allowlist, detector evasion, production retry behavior, time limit, account selection, quota handling, or persistence behavior changes are introduced.

The updated library test build succeeded and remained source-stable:

- source fingerprint: `59513AB0B829393BC8995A41BEF6E957780812E48E1C339A762C8C57AE12F0BE`;
- test artifact SHA256: `0DF0570FFF73A8A94713E43F0688729072A2235B0931D77D7176D73FDD9C8AD8`;
- test artifact size: 229,306,368 bytes;
- all five tests in `modules::codex_native_api::diagnostics::connection_metadata_tests::` passed, zero failed/ignored, in 2.06 seconds;
- both build and test source fingerprints were stable and equal.

The previous complete 198-test result, six fixed upload controls, and CLI contracts remain evidence for Build 8, not a claim that all 198 were rerun on Build 9. This follow-up reruns the affected five-test group; the one-line diff is test-only and the production implementation is unchanged. The original failed CodeQL result is retained as historical evidence. New-head CI results must be read from the corresponding GitHub checks rather than inherited from the previous head.

See [follow-up results and source delta](followup-results.json), [original complete report](REPORT.md), and [original 198-test receipts](runtime-results.json). This follow-up is not a Release, WebView, installation, real-account, or production recovery validation.
