use serde::Serialize;

#[derive(Debug, Serialize, Clone, Copy)]
pub struct Position {
    pub line: u32,
    pub character: u32,
}

#[derive(Debug, Serialize, Clone, Copy)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}

pub fn offset_to_position(source: &str, offset: usize) -> Option<Position> {
    let mut line = 0;
    let mut character = 0;
    let mut is_prev_carriage_return = false;

    for ch in source.get(..offset)?.chars() {
        match ch {
            '\n' if is_prev_carriage_return => {}
            '\n' | '\r' => {
                line += 1;
                character = 0;
            }
            _ => character += ch.len_utf16() as u32,
        }
        is_prev_carriage_return = ch == '\r';
    }

    Some(Position { line, character })
}

pub fn span_to_range(source: &str, span: std::ops::Range<usize>) -> Option<Range> {
    let start_position = offset_to_position(source, span.start)?;
    let end_position = offset_to_position(source, span.end)?;
    Some(Range {
        start: start_position,
        end: end_position,
    })
}

#[cfg(test)]
mod tests {
    use super::offset_to_position;

    #[test]
    fn line_endings_count_once_without_losing_bytes() {
        for source in ["a\nb", "a\rb", "a\r\nb"] {
            let position = offset_to_position(source, source.len() - 1).unwrap();
            assert_eq!((position.line, position.character), (1, 0));
        }
    }

    #[test]
    fn mixed_endings_preserve_utf16_columns_and_byte_boundaries() {
        let source = "a\rb\n\r\n🔥";
        let end = offset_to_position(source, source.len()).unwrap();
        assert_eq!((end.line, end.character), (3, 2));
        assert!(offset_to_position(source, source.len() - 1).is_none());
        assert!(offset_to_position(source, source.len() + 1).is_none());
    }
}
