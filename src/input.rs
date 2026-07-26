use crossterm::event::{KeyCode, KeyEvent};

#[derive(Debug, Default, Clone)]
pub struct Input {
    value: String,
    cursor: usize,
}

impl Input {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn is_empty(&self) -> bool {
        self.value.is_empty()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn clear(&mut self) {
        self.value.clear();
        self.cursor = 0;
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char(c) => self.insert(c),
            KeyCode::Backspace => self.backspace(),
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.char_count()),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.char_count(),
            _ => {}
        }
    }

    fn char_count(&self) -> usize {
        self.value.chars().count()
    }

    fn byte_offset(&self, char_index: usize) -> usize {
        self.value
            .char_indices()
            .nth(char_index)
            .map(|(offset, _)| offset)
            .unwrap_or(self.value.len())
    }

    fn insert(&mut self, c: char) {
        let at = self.byte_offset(self.cursor);
        self.value.insert(at, c);
        self.cursor += 1;
    }

    fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let remove_at = self.byte_offset(self.cursor - 1);
        self.value.remove(remove_at);
        self.cursor -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent};

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::from(code)
    }

    fn typed(text: &str) -> Input {
        let mut input = Input::new();
        for c in text.chars() {
            input.handle_key(press(KeyCode::Char(c)));
        }
        input
    }

    #[test]
    fn new_is_empty_with_cursor_at_zero() {
        let input = Input::new();
        assert_eq!(input.value(), "");
        assert!(input.is_empty());
        assert_eq!(input.cursor(), 0);
    }

    #[test]
    fn typing_appends_and_advances_the_cursor() {
        let input = typed("ord");
        assert_eq!(input.value(), "ord");
        assert_eq!(input.cursor(), 3);
        assert!(!input.is_empty());
    }

    #[test]
    fn backspace_removes_the_char_before_the_cursor() {
        let mut input = typed("ord");
        input.handle_key(press(KeyCode::Backspace));
        assert_eq!(input.value(), "or");
        assert_eq!(input.cursor(), 2);
    }

    #[test]
    fn backspace_at_the_start_is_a_noop() {
        let mut input = Input::new();
        input.handle_key(press(KeyCode::Backspace));
        assert_eq!(input.value(), "");
        assert_eq!(input.cursor(), 0);
    }

    #[test]
    fn left_and_right_move_and_clamp_the_cursor() {
        let mut input = typed("ab");
        input.handle_key(press(KeyCode::Left));
        input.handle_key(press(KeyCode::Left));
        input.handle_key(press(KeyCode::Left));
        assert_eq!(input.cursor(), 0);
        input.handle_key(press(KeyCode::Right));
        input.handle_key(press(KeyCode::Right));
        input.handle_key(press(KeyCode::Right));
        assert_eq!(input.cursor(), 2);
    }

    #[test]
    fn insert_happens_at_the_cursor() {
        let mut input = typed("ac");
        input.handle_key(press(KeyCode::Left));
        input.handle_key(press(KeyCode::Char('b')));
        assert_eq!(input.value(), "abc");
        assert_eq!(input.cursor(), 2);
    }

    #[test]
    fn home_and_end_jump_to_the_edges() {
        let mut input = typed("abc");
        input.handle_key(press(KeyCode::Home));
        assert_eq!(input.cursor(), 0);
        input.handle_key(press(KeyCode::End));
        assert_eq!(input.cursor(), 3);
    }

    #[test]
    fn handles_multibyte_characters_by_char_not_byte() {
        let mut input = typed("café");
        assert_eq!(input.cursor(), 4);
        input.handle_key(press(KeyCode::Backspace));
        assert_eq!(input.value(), "caf");
        assert_eq!(input.cursor(), 3);
    }

    #[test]
    fn clear_resets_value_and_cursor() {
        let mut input = typed("abc");
        input.clear();
        assert_eq!(input.value(), "");
        assert_eq!(input.cursor(), 0);
    }
}
