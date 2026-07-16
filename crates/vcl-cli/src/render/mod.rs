//! Output renderers. `lint` (human/json/sarif — static-analysis formats) and
//! `test` (human/json/junit — test-result formats) get their own modules
//! since the formats mean different things (a SARIF result and a JUnit
//! result are not interchangeable) even though the module shape mirrors.

pub mod lint;
pub mod test;
