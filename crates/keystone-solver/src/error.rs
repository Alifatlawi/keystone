use keystone_core::message::Topic;
use keystone_core::{Message, Model};
use thiserror::Error;

/// Why an analysis did not run to the end. [`AnalysisError::message`] gives
/// it as a [`Message`] with the objects involved, the likely cause and what
/// to do; `Display` gives its text.
#[derive(Debug, Clone, Error, PartialEq)]
pub enum AnalysisError {
    #[error("the model has definition errors: {0}")]
    InvalidModel(String),
    /// A mechanism: the equation of `joint` (or a diaphragm) `dof` has no
    /// stiffness. `message` names the cause found at the joint.
    #[error("{}", .message.text)]
    Unstable { joint: String, dof: &'static str, message: Box<Message> },
    /// Stiffness lost under the P-Delta loads.
    #[error("{}", .message.text)]
    Buckled { joint: String, dof: &'static str, message: Box<Message> },
    #[error("P-Delta did not converge in {0} iterations")]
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

impl AnalysisError {
    /// The error as a message: what is wrong, the objects involved (linked
    /// by name for errors that carry only text), the likely cause and what
    /// to do.
    pub fn message(&self, model: &Model) -> Message {
        let text = self.to_string();
        let m = match self {
            Self::Unstable { message, .. } | Self::Buckled { message, .. } => return (**message).clone(),
            Self::InvalidModel(errors) => {
                let n = errors.split("; ").count();
                Message::error(format!("The analysis did not run: the model has {} definition error(s): {errors}", n))
                    .cause("a definition refers to something that was deleted, or a value is out of range")
                    .help("Analyze › Check model… lists each error with its object; fix them and run the analysis again.")
                    .open(Topic::ModelCheck)
            }
            Self::PDeltaNotConverged(n) => Message::error(format!("P-Delta did not converge in {n} iterations"))
                .cause("the structure is close to buckling under the P-Delta loads, or the convergence tolerance is very tight")
                .help("Check the P-Delta load factors and the member sizes and bracing, or allow more iterations.")
                .open(Topic::AnalysisOptions),
            Self::Modal(s) => Message::error(format!("Modal analysis failed: {s}"))
                .cause("mass on degrees of freedom without stiffness, or a stiffness matrix that is nearly singular")
                .help("Run Analyze › Check model… and check the supports, releases and masses.")
                .open(Topic::LoadCases),
            Self::Spectrum(s) => {
                let topic = if s.contains("spectrum function") { Topic::ResponseSpectra } else { Topic::LoadCases };
                Message::error(format!("Response spectrum analysis failed: {s}"))
                    .help("Check the response spectrum case and its modal case and spectrum functions.")
                    .open(topic)
            }
            Self::TimeHistory(s) => {
                let topic = if s.contains("time function") { Topic::TimeFunctions } else { Topic::LoadCases };
                Message::error(format!("Time history analysis failed: {s}"))
                    .help("Check the time history case, its modal case and time functions.")
                    .open(topic)
            }
            Self::Combination(s) => Message::error(format!("Load combination error: {s}"))
                .help("Edit the combination so that it refers only to existing cases and combinations, without a loop.")
                .open(Topic::Combinations),
            Self::Solver(s) => Message::error(format!("The equation solver failed: {s}"))
                .cause("the model needs more memory than is available, or a property is zero, infinite or not a number")
                .help("Run Analyze › Check model… and check the material and section properties; for very large models free memory or use the other equation solver (Analyze › Analysis options…).")
                .open(Topic::AnalysisOptions),
        };
        debug_assert!(!text.is_empty());
        m.linked(model)
    }
}
