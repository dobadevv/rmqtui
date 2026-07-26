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

    pub fn with_value(value: &str) -> Self {
        Self {
            value: value.to_string(),
            cursor: value.chars().count(),
        }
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

#[derive(Debug, Clone)]
pub struct FormField {
    pub label: String,
    pub input: Input,
}

#[derive(Debug, Clone)]
pub struct Form {
    fields: Vec<FormField>,
    focused: usize,
}

impl Form {
    pub fn new(fields: &[(&str, &str)]) -> Self {
        let fields = fields
            .iter()
            .map(|(label, default)| FormField {
                label: (*label).to_string(),
                input: Input::with_value(default),
            })
            .collect();
        Self { fields, focused: 0 }
    }

    pub fn fields(&self) -> &[FormField] {
        &self.fields
    }

    pub fn focused(&self) -> usize {
        self.focused
    }

    pub fn focus_next(&mut self) {
        if !self.fields.is_empty() {
            self.focused = (self.focused + 1) % self.fields.len();
        }
    }

    pub fn focus_previous(&mut self) {
        if !self.fields.is_empty() {
            self.focused = if self.focused == 0 {
                self.fields.len() - 1
            } else {
                self.focused - 1
            };
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if let Some(field) = self.fields.get_mut(self.focused) {
            field.input.handle_key(key);
        }
    }

    pub fn value(&self, index: usize) -> &str {
        self.fields
            .get(index)
            .map_or("", |field| field.input.value())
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

    #[test]
    fn with_value_places_the_cursor_at_the_end() {
        let input = Input::with_value("topic");
        assert_eq!(input.value(), "topic");
        assert_eq!(input.cursor(), 5);
    }

    #[test]
    fn form_seeds_labels_and_defaults_with_focus_on_the_first_field() {
        let form = Form::new(&[("name", ""), ("durable", "true")]);
        assert_eq!(form.fields().len(), 2);
        assert_eq!(form.fields()[0].label, "name");
        assert_eq!(form.value(0), "");
        assert_eq!(form.value(1), "true");
        assert_eq!(form.focused(), 0);
    }

    #[test]
    fn focus_next_and_previous_wrap_around() {
        let mut form = Form::new(&[("a", ""), ("b", ""), ("c", "")]);
        form.focus_next();
        assert_eq!(form.focused(), 1);
        form.focus_previous();
        form.focus_previous();
        assert_eq!(form.focused(), 2);
    }

    #[test]
    fn handle_key_edits_only_the_focused_field() {
        let mut form = Form::new(&[("a", ""), ("b", "")]);
        form.focus_next();
        for c in "xy".chars() {
            form.handle_key(press(KeyCode::Char(c)));
        }
        assert_eq!(form.value(0), "");
        assert_eq!(form.value(1), "xy");
    }
}
