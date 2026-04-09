use stark_core::agent::orchestrator::OrchestratorEvent;

#[derive(Debug, Clone)]
pub enum AppMessage {
    Action(String),
    SetField(String, String),
    AgentResponse(OrchestratorEvent),
    OpenUrl(String),
    ImageDownloaded(String, Vec<u8>),
    PickFile(String),
    FileSelected(String, String),
}
