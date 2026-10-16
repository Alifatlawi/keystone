use thiserror::Error;

#[derive(Debug, Clone, Error, PartialEq)]
pub enum AnalysisError {
    #[error("the model is not valid: {0}")]
    InvalidModel(String),
    #[error("the structure is unstable (a mechanism) at joint '{joint}' {dof}; check supports and releases")]
    Unstable { joint: String, dof: &'static str },
    #[error("P-Delta: the structure buckles under the P-Delta loads (stiffness lost at joint '{joint}' {dof})")]
    Buckled { joint: String, dof: &'static str },
    #[error("P-Delta iteration did not converge in {0} iterations")]
    PDeltaNotConverged(usize),
    #[error("modal analysis failed: {0}")]
    Modal(String),
    #[error("response spectrum analysis failed: {0}")]
    Spectrum(String),
    #[error("time history analysis failed: {0}")]
    TimeHistory(String),
    #[error("load combination error: {0}")]
    Combination(String),
    #[error("the equation solver failed: {0}")]
    Solver(String),
}
