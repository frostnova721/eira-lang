#[repr(usize)]
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum TokenType {
    // Keywords
    Tether, // imports
    Bind,
    Mark,
    Seal, // variable declarations
    Cast, // invocation
    Secret,
    Forge,  // access modifiers
    Spell,  // function
    Tome,   // class
    Sign,   // struct
    Attune, // method pairing for struct
    Fate,
    Divert, // If/Else like divert if its not a fate
    While,
    True,
    False,
    Release, // return
    // Maybe, // yeah maybe
    Refers,    // inheritance
    Origin,    // super
    Ego,       // this/self (ego as in sense of self)
    Chant,     // print
    Alias,     // type aliasing
    Glyph,     // enum
    Sever,     // break
    Flow,      // continue
    Weave,     // types (more like set of behaviours)d
    Deck,      // array type
    Vanish,    // sets a Maybe<T> to empty
    Manifests, // returns bool value on the presence of a value in Maybe<T>
    Long,      // async spell
    Bide,      // await a promise
    
    Ethereal, // spell declared in Eira, implemented by the host

    // Connector words
    With, // used in casting

    // Symbols
    SemiColon, // ;
    Colon,
    ColonColon,
    QuestionMark, // colon for typing and their pair for the thing(?:)!
    QuestionDot,  // ?. for safe navigation
    Equal,
    EqualEqual, // =
    Greater,
    GreaterEqual, // >
    Less,
    LessEqual, // <
    Bang,
    BangEqual, // !
    Minus,
    Plus,
    Star,
    Slash,
    Percent, // arithematic
    Dot,     // .
    DotDot,  // ..
    Comma,   // ,
    ParenLeft,
    ParenRight,
    BraceLeft,
    BraceRight,
    SquareLeft,
    SquareRight,
    And,
    AndAnd, // &
    Or,
    OrOr,       // |
    Tilde,      // ~
    TildeTilde,  // ~~
    Underscore, // _

    Identifier,
    Number,
    String,
    InterpolateStart, // @ and maybe ( in a string
    InterpolateEnd,   // ) inside a string, closing the interpolation
    Error,
    Eof, // well.. idk
}
