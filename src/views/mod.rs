/// Which screen the app is showing. Phase B ships only the queues browse view;
/// spec §8.4 adds Exchanges/Bindings/Detail/forms/Peek/Tail/Help in later phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Queues,
    Exchanges,
    Bindings,
    Detail,
    NewQueue,
    NewExchange,
    NewBinding,
    Confirm,
    Publish,
    Peek,
    Tail,
    Help,
}

impl View {
    /// Short human label shown in the status bar.
    pub fn title(&self) -> &'static str {
        match self {
            View::Queues => "Queues",
            View::Exchanges => "Exchanges",
            View::Bindings => "Bindings",
            View::Detail => "Detail",
            View::NewQueue => "New Queue",
            View::NewExchange => "New Exchange",
            View::NewBinding => "New Binding",
            View::Confirm => "Confirm",
            View::Publish => "Publish",
            View::Peek => "Peek",
            View::Tail => "Tail",
            View::Help => "Help",
        }
    }

    /// Index of this view in the top tab strip, or `None` if the view has no
    /// tab (only the three browse views appear in the strip).
    pub fn tab_index(&self) -> Option<usize> {
        match self {
            View::Queues => Some(0),
            View::Exchanges => Some(1),
            View::Bindings => Some(2),
            _ => None,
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
            View::NewQueue
            | View::NewExchange
            | View::NewBinding
            | View::Confirm
            | View::Publish
            | View::Peek
            | View::Tail
            | View::Help => View::Queues,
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
    fn form_and_confirm_views_have_titles() {
        assert_eq!(View::NewQueue.title(), "New Queue");
        assert_eq!(View::NewExchange.title(), "New Exchange");
        assert_eq!(View::NewBinding.title(), "New Binding");
        assert_eq!(View::Confirm.title(), "Confirm");
    }

    #[test]
    fn publish_view_has_a_title() {
        assert_eq!(View::Publish.title(), "Publish");
    }

    #[test]
    fn message_views_have_titles() {
        assert_eq!(View::Peek.title(), "Peek");
        assert_eq!(View::Tail.title(), "Tail");
    }

    #[test]
    fn help_view_has_a_title() {
        assert_eq!(View::Help.title(), "Help");
    }

    #[test]
    fn tab_cycle_skips_help_view() {
        assert_eq!(View::Help.next(), View::Queues);
    }

    #[test]
    fn tab_cycle_skips_message_views() {
        assert_eq!(View::Peek.next(), View::Queues);
        assert_eq!(View::Tail.next(), View::Queues);
    }

    #[test]
    fn tab_index_maps_browse_views_in_order() {
        assert_eq!(View::Queues.tab_index(), Some(0));
        assert_eq!(View::Exchanges.tab_index(), Some(1));
        assert_eq!(View::Bindings.tab_index(), Some(2));
    }

    #[test]
    fn tab_index_is_none_for_non_browse_views() {
        assert_eq!(View::Detail.tab_index(), None);
        assert_eq!(View::NewQueue.tab_index(), None);
        assert_eq!(View::Publish.tab_index(), None);
        assert_eq!(View::Peek.tab_index(), None);
        assert_eq!(View::Tail.tab_index(), None);
        assert_eq!(View::Help.tab_index(), None);
    }

    #[test]
    fn next_cycles_queues_exchanges_bindings_and_wraps() {
        assert_eq!(View::Queues.next(), View::Exchanges);
        assert_eq!(View::Exchanges.next(), View::Bindings);
        assert_eq!(View::Bindings.next(), View::Queues);
    }
}
