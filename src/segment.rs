use crate::style::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentKind {
    Status,
    Env,
    Context,
    Dir,
    Git,
}

/// In the last-resort overflow case, lower priority segments disappear first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Low,
    Normal,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    /// None restores the segment foreground, not the previous span's foreground.
    pub fg: Option<Color>,
}

impl Span {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            fg: None,
        }
    }

    pub fn colored(text: impl Into<String>, fg: Color) -> Self {
        Self {
            text: text.into(),
            fg: Some(fg),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub kind: SegmentKind,
    pub priority: Priority,
    pub bg: Color,
    pub fg: Color,
    pub spans: Vec<Span>,
    /// None keeps the original spans. An empty representation hides the segment.
    pub short_spans: Option<Vec<Span>>,
}

impl Segment {
    pub fn new(kind: SegmentKind, bg: Color, fg: Color, spans: Vec<Span>) -> Self {
        let priority = match kind {
            SegmentKind::Env | SegmentKind::Context => Priority::Low,
            SegmentKind::Git => Priority::Normal,
            SegmentKind::Status | SegmentKind::Dir => Priority::High,
        };
        Self {
            kind,
            priority,
            bg,
            fg,
            spans,
            short_spans: None,
        }
    }
}
