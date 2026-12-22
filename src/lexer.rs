#[derive(Debug, PartialEq, Clone)]
pub enum Token {
    // Delimiters
    OpenBrace,
    CloseBrace,
    OpenParenthesis,
    CloseParenthesis,
    Semicolon,
    Comma,

    // Keywords
    IntKeyword,
    FloatKeyword,
    DoubleKeyword,
    CharKeyword,
    BoolKeyword,
    VoidKeyword,
    ReturnKeyword,
    IfKeyword,
    ElseKeyword,
    ForKeyword,
    WhileKeyword,
    BreakKeyword,
    ContinueKeyword,

    // Operators
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Ampersand,
    PlusPlus,
    MinusMinus,
    Equal,
    PlusEqual,
    MinusEqual,
    StarEqual,
    SlashEqual,
    EqualEqual,
    BangEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    AndAnd,
    OrOr,
    Bang,

    // Literals & Identifiers
    Identifier(String),
    IntLiteral(i64),
    FloatLiteral(f64),
    StringLiteral(String),
    CharLiteral(char),
    BoolLiteral(bool),

    // Comments
    LineComment(String),
    BlockComment(String),
}

#[derive(Debug, PartialEq, Clone)]
pub struct SpannedToken {
    pub token: Token,
    pub line: usize,
    pub col: usize,
}

pub struct Lexer {
    input: Vec<char>,
    position: usize,
    line: usize,
    col: usize,
}

impl Lexer {
    pub fn new(source: &str) -> Self {
        Self {
            input: source.chars().collect(),
            position: 0,
            line: 1,
            col: 1,
        }
    }

    fn peek(&self) -> Option<char> {
        self.input.get(self.position).copied()
    }

    fn peek_next(&self) -> Option<char> {
        self.input.get(self.position + 1).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.position += 1;
        if ch == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(ch)
    }

    fn read_identifier_and_keyword(&mut self) -> Token {
        let mut word = String::new();

        while let Some(ch) = self.peek() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                word.push(self.advance().unwrap());
            } else {
                break;
            }
        }

        match word.as_str() {
            "int" => Token::IntKeyword,
            "float" => Token::FloatKeyword,
            "double" => Token::DoubleKeyword,
            "char" => Token::CharKeyword,
            "bool" => Token::BoolKeyword,
            "void" => Token::VoidKeyword,
            "return" => Token::ReturnKeyword,
            "if" => Token::IfKeyword,
            "else" => Token::ElseKeyword,
            "for" => Token::ForKeyword,
            "while" => Token::WhileKeyword,
            "break" => Token::BreakKeyword,
            "continue" => Token::ContinueKeyword,
            "true" => Token::BoolLiteral(true),
            "false" => Token::BoolLiteral(false),
            _ => Token::Identifier(word),
        }
    }

    fn read_number(&mut self, line: usize, col: usize) -> Result<Token, String> {
        let mut num_str = String::new();
        let mut is_float = false;

        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() {
                num_str.push(self.advance().unwrap());
            } else if ch == '.' {
                if is_float {
                    return Err(format!(
                        "Invalid number literal '{}' at {}:{}",
                        num_str, line, col
                    ));
                }
                is_float = true;
                num_str.push(self.advance().unwrap());
            } else {
                break;
            }
        }

        // Allow optional C float suffix 'f' / 'F'
        if is_float && matches!(self.peek(), Some('f' | 'F')) {
            self.advance();
        }

        if is_float {
            num_str
                .parse::<f64>()
                .map(Token::FloatLiteral)
                .map_err(|e| format!("Invalid float '{}' at {}:{}: {}", num_str, line, col, e))
        } else {
            num_str
                .parse::<i64>()
                .map(Token::IntLiteral)
                .map_err(|e| format!("Invalid integer '{}' at {}:{}: {}", num_str, line, col, e))
        }
    }

    fn read_escape_char(&mut self, line: usize, col: usize) -> Result<char, String> {
        let esc = self
            .advance()
            .ok_or_else(|| format!("Unterminated escape sequence at {}:{}", line, col))?;
        match esc {
            'n' => Ok('\n'),
            'r' => Ok('\r'),
            't' => Ok('\t'),
            '\\' => Ok('\\'),
            '"' => Ok('"'),
            '\'' => Ok('\''),
            '0' => Ok('\0'),
            other => Err(format!(
                "Unknown escape sequence '\\{}' at {}:{}",
                other, line, col
            )),
        }
    }

    fn read_string(&mut self, line: usize, col: usize) -> Result<Token, String> {
        self.advance(); // consume opening '"'
        let mut value = String::new();

        loop {
            match self.peek() {
                Some('"') => {
                    self.advance();
                    return Ok(Token::StringLiteral(value));
                }
                Some('\\') => {
                    self.advance();
                    let ch = self.read_escape_char(self.line, self.col)?;
                    value.push(ch);
                }
                Some('\n') | None => {
                    return Err(format!("Unterminated string literal at {}:{}", line, col));
                }
                Some(_) => {
                    value.push(self.advance().unwrap());
                }
            }
        }
    }

    fn read_char(&mut self, line: usize, col: usize) -> Result<Token, String> {
        self.advance(); // consume opening '\''
        let ch = match self.peek() {
            Some('\\') => {
                self.advance();
                self.read_escape_char(self.line, self.col)?
            }
            Some('\'') | Some('\n') | None => {
                return Err(format!("Invalid or empty char literal at {}:{}", line, col));
            }
            Some(_) => self.advance().unwrap(),
        };

        if self.peek() != Some('\'') {
            return Err(format!("Unterminated char literal at {}:{}", line, col));
        }
        self.advance(); // consume closing '\''
        Ok(Token::CharLiteral(ch))
    }

    fn read_line_comment(&mut self) -> Token {
        let mut text = String::new();
        while let Some(ch) = self.peek() {
            if ch == '\n' {
                break;
            }
            if ch != '\r' {
                text.push(ch);
            }
            self.advance();
        }
        Token::LineComment(text)
    }

    fn read_block_comment(&mut self, line: usize, col: usize) -> Result<Token, String> {
        let mut text = String::new();
        loop {
            match (self.peek(), self.peek_next()) {
                (Some('*'), Some('/')) => {
                    self.advance();
                    self.advance();
                    return Ok(Token::BlockComment(text));
                }
                (Some(_), _) => {
                    let ch = self.advance().unwrap();
                    if ch != '\r' {
                        text.push(ch);
                    }
                }
                (None, _) => {
                    return Err(format!("Unterminated block comment at {}:{}", line, col));
                }
            }
        }
    }

    pub fn tokenize_spanned(&mut self) -> Result<Vec<SpannedToken>, String> {
        let mut tokens = Vec::new();

        while let Some(ch) = self.peek() {
            if ch.is_whitespace() {
                self.advance();
                continue;
            }

            let line = self.line;
            let col = self.col;

            let token = match ch {
                '{' => {
                    self.advance();
                    Token::OpenBrace
                }
                '}' => {
                    self.advance();
                    Token::CloseBrace
                }
                '(' => {
                    self.advance();
                    Token::OpenParenthesis
                }
                ')' => {
                    self.advance();
                    Token::CloseParenthesis
                }
                ';' => {
                    self.advance();
                    Token::Semicolon
                }
                ',' => {
                    self.advance();
                    Token::Comma
                }
                '+' => {
                    self.advance();
                    match self.peek() {
                        Some('+') => {
                            self.advance();
                            Token::PlusPlus
                        }
                        Some('=') => {
                            self.advance();
                            Token::PlusEqual
                        }
                        _ => Token::Plus,
                    }
                }
                '-' => {
                    self.advance();
                    match self.peek() {
                        Some('-') => {
                            self.advance();
                            Token::MinusMinus
                        }
                        Some('=') => {
                            self.advance();
                            Token::MinusEqual
                        }
                        _ => Token::Minus,
                    }
                }
                '*' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        Token::StarEqual
                    } else {
                        Token::Star
                    }
                }
                '/' => {
                    self.advance();
                    match self.peek() {
                        Some('/') => {
                            self.advance();
                            self.read_line_comment()
                        }
                        Some('*') => {
                            self.advance();
                            self.read_block_comment(line, col)?
                        }
                        Some('=') => {
                            self.advance();
                            Token::SlashEqual
                        }
                        _ => Token::Slash,
                    }
                }
                '%' => {
                    self.advance();
                    Token::Percent
                }
                '&' => {
                    self.advance();
                    if self.peek() == Some('&') {
                        self.advance();
                        Token::AndAnd
                    } else {
                        Token::Ampersand
                    }
                }
                '=' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        Token::EqualEqual
                    } else {
                        Token::Equal
                    }
                }
                '!' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        Token::BangEqual
                    } else {
                        Token::Bang
                    }
                }
                '<' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        Token::LessEqual
                    } else {
                        Token::Less
                    }
                }
                '>' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        Token::GreaterEqual
                    } else {
                        Token::Greater
                    }
                }
                '|' => {
                    self.advance();
                    if self.peek() == Some('|') {
                        self.advance();
                        Token::OrOr
                    } else {
                        return Err(format!(
                            "Unexpected character '|' at {}:{} (did you mean '||'?)",
                            line, col
                        ));
                    }
                }
                '"' => self.read_string(line, col)?,
                '\'' => self.read_char(line, col)?,
                '#' => {
                    // Preserve simple preprocessor directives (like #include <stdio.h>) as comments
                    let mut directive = String::from(" ");
                    while let Some(c) = self.peek() {
                        if c == '\n' {
                            break;
                        }
                        if c != '\r' {
                            directive.push(c);
                        }
                        self.advance();
                    }
                    Token::LineComment(directive)
                }
                c if c.is_ascii_alphabetic() || c == '_' => self.read_identifier_and_keyword(),
                c if c.is_ascii_digit() => self.read_number(line, col)?,
                _ => {
                    return Err(format!("Unexpected character '{}' at {}:{}", ch, line, col));
                }
            };

            tokens.push(SpannedToken { token, line, col });
        }

        Ok(tokens)
    }
}
