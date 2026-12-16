use crate::Token::IntKeyword;

#[derive(Debug, PartialEq, Clone)]
pub enum Token {
    OpenBrace,
    CloseBrace,
    OpenParenthesis,
    CloseParenthesis,
    Semicolon,
    IntKeyword,
    ReturnKeyword,
    Identifier(String),
    IntLiteral(i64),
}

pub struct Lexer {
    input: Vec<char>,
    position: usize,
}

impl Lexer {
    pub fn new(source: &str) -> Self {
        Self {
            input: source.chars().collect(),
            position: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.input.get(self.position).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.position += 1;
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
            "return" => Token::ReturnKeyword,
            _ => Token::Identifier(word),
        }
    }

    fn read_integer(&mut self) -> Result<Token, String> {
        let mut num_str = String::new();

        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() {
                num_str.push(self.advance().unwrap());
            } else {
                break;
            }
        }

        match num_str.parse::<i64>() {
            Ok(number) => Ok(Token::IntLiteral(number)),
            Err(e) => Err(format!("Invalid integer '{}': {}", num_str, e)),
        }
    }
    pub fn tokenize(&mut self) -> Result<Vec<Token>, String> {
        let mut tokens = Vec::new();

        while let Some(ch) = self.peek() {
            if ch.is_whitespace() {
                self.advance();
                continue;
            }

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
                c if c.is_ascii_alphabetic() => self.read_identifier_and_keyword(),
                c if c.is_ascii_digit() => self.read_integer()?,
                _ => {
                    return Err(format!(
                        "Unexpected character '{}' at position {}",
                        ch, self.position
                    ));
                }
            };

            tokens.push(token);
        }

        Ok(tokens)
    }
}

fn main() {
    let code = "int main() { return 42; }";
    let mut lex = Lexer::new(code);

    match lex.tokenize() {
        Ok(tokens) => {
            for token in tokens {
                println!("{:?}", token);
            }
        }
        Err(err) => {
            eprintln!("Lexer Error: {}", err);
        }
    }
}
