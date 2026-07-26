/// Which screen the app is showing. Phase B ships only the queues browse view;
/// spec §8.4 adds Exchanges/Bindings/Detail/forms/Peek/Tail/Help in later phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Queues,
    Exchanges,
    Bindings,
    Detail,
}

impl View {
    /// Short human label shown in the status bar.
    pub fn title(&self) -> &'static str {
        match self {
            View::Queues => "Queues",
            View::Exchanges => "Exchanges",
            View::Bindings => "Bindings",
            View::Detail => "Detail",
        }
    }

    /// The next browse view, for `Tab` cycling. Detail is not part of the
    /// cycle, but maps back to Queues if reached directly.
    pub fn next(&self) -> View {
        match self {
            View::Queues => View::Exchanges,
            View::Exchanges => View::Bindings,
            View::Bindings => View::Queues,
            View::Detail => View::Queues,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_view_has_a_human_title() {
        assert_eq!(View::Queues.title(), "Queues");
        assert_eq!(View::Exchanges.title(), "Exchanges");
        assert_eq!(View::Bindings.title(), "Bindings");
    }

    #[test]
    fn detail_view_has_a_title() {
        assert_eq!(View::Detail.title(), "Detail");
    }

    #[test]
    fn next_cycles_queues_exchanges_bindings_and_wraps() {
        assert_eq!(View::Queues.next(), View::Exchanges);
        assert_eq!(View::Exchanges.next(), View::Bindings);
        assert_eq!(View::Bindings.next(), View::Queues);
    }
}
