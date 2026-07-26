/// Which screen the app is showing. Phase B ships only the queues browse view;
/// spec §8.4 adds Exchanges/Bindings/Detail/forms/Peek/Tail/Help in later phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Queues,
}

impl View {
    /// Short human label shown in the status bar.
    pub fn title(&self) -> &'static str {
        match self {
            View::Queues => "Queues",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queues_view_has_a_human_title() {
        assert_eq!(View::Queues.title(), "Queues");
    }
}
