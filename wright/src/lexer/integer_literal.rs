//! Implementation for lexing integer and float literals.

use super::{
    Lexer,
    token::{Token, TokenTy},
};

/// Count the bytes at the start of `bytes` that are digits in the given radix or underscores.
fn digits_and_underscores(bytes: &[u8], radix: u32) -> usize {
    bytes
        .iter()
        .take_while(|b| **b == b'_' || (**b as char).is_digit(radix))
        .count()
}

/// Attempt to lex and consume a [TokenTy::IntegerLiteral] or [TokenTy::FloatLiteral] from the lexer.
///
/// Integer literals may have a radix prefix (`0x`, `0X`, `0o`, `0b`, `0B`) and may contain underscores after their
/// first digit. Float literals are always decimal, and have a fractional part (`1.5`), an exponent (`1e10`), or both
/// (`1.5e-3`). A `.` is only considered part of a float if it is followed by a decimal digit, so `1..2` and `1.foo`
/// lex the way you would expect.
pub fn try_consume_number_literal(lexer: &mut Lexer) -> Option<Token> {
    // All the characters in a number literal are ASCII, so work with bytes directly.
    let bytes: &[u8] = lexer.remaining.as_str().as_bytes();

    // We can only continue lexing if the first byte exists and is an ascii decimal digit.
    if !bytes.first()?.is_ascii_digit() {
        return None;
    }

    // Handle radix prefixes.
    let radix: Option<u32> = match bytes {
        [b'0', b'x' | b'X', ..] => Some(16),
        [b'0', b'b' | b'B', ..] => Some(2),
        [b'0', b'o', ..] => Some(8),
        _ => None,
    };

    if let Some(radix) = radix {
        // The first character after the prefix is required to be a digit, not underscore.
        if !bytes.get(2).is_some_and(|b| (*b as char).is_digit(radix)) {
            return None;
        }

        let len = 2 + digits_and_underscores(&bytes[2..], radix);
        return Some(lexer.split_token(len, TokenTy::IntegerLiteral));
    }

    // Decimal integer part.
    let mut len = digits_and_underscores(bytes, 10);
    let mut is_float = false;

    // Fractional part -- only if the dot is followed by a digit.
    if bytes.get(len) == Some(&b'.') && bytes.get(len + 1).is_some_and(u8::is_ascii_digit) {
        is_float = true;
        len += 1 + digits_and_underscores(&bytes[len + 1..], 10);
    }

    // Exponent -- only if it's followed by (an optionally signed) digit.
    if matches!(bytes.get(len), Some(b'e' | b'E')) {
        let sign_len = usize::from(matches!(bytes.get(len + 1), Some(b'+' | b'-')));

        if bytes
            .get(len + 1 + sign_len)
            .is_some_and(u8::is_ascii_digit)
        {
            is_float = true;
            len += 1 + sign_len + digits_and_underscores(&bytes[len + 1 + sign_len..], 10);
        }
    }

    let variant = if is_float {
        TokenTy::FloatLiteral
    } else {
        TokenTy::IntegerLiteral
    };

    Some(lexer.split_token(len, variant))
}

#[cfg(test)]
mod tests {
    use super::try_consume_number_literal;
    use super::{Lexer, TokenTy};

    fn lex_one(source: &'static str) -> Option<(TokenTy, String)> {
        let mut lexer = Lexer::new_test(source);
        try_consume_number_literal(&mut lexer).map(|t| (t.variant, t.fragment.as_str().to_owned()))
    }

    #[test]
    fn integer_literal() {
        let mut lexer = Lexer::new_test("123_456_789.");

        let token = lexer.next_token().unwrap();

        assert_eq!(token.fragment.as_str(), "123_456_789");
        assert_eq!(token.variant, TokenTy::IntegerLiteral);
        assert_eq!(lexer.remaining.as_str(), ".");
    }

    #[test]
    fn cant_start_with_underscore() {
        let mut lexer = Lexer::new_test("0x__10");

        assert!(try_consume_number_literal(&mut lexer).is_none());

        assert_eq!(lexer.remaining.as_str(), "0x__10");
    }

    #[test]
    fn radix_prefixes() {
        assert_eq!(lex_one("0xFF_ff"), Some((TokenTy::IntegerLiteral, "0xFF_ff".into())));
        assert_eq!(lex_one("0b1012"), Some((TokenTy::IntegerLiteral, "0b101".into())));
        assert_eq!(lex_one("0o777"), Some((TokenTy::IntegerLiteral, "0o777".into())));
        assert_eq!(lex_one("0x1.5"), Some((TokenTy::IntegerLiteral, "0x1".into())));
    }

    #[test]
    fn floats() {
        assert_eq!(lex_one("1.5"), Some((TokenTy::FloatLiteral, "1.5".into())));
        assert_eq!(lex_one("1_000.000_1"), Some((TokenTy::FloatLiteral, "1_000.000_1".into())));
        assert_eq!(lex_one("1e10"), Some((TokenTy::FloatLiteral, "1e10".into())));
        assert_eq!(lex_one("2.5E-3"), Some((TokenTy::FloatLiteral, "2.5E-3".into())));
        assert_eq!(lex_one("2.5e+3x"), Some((TokenTy::FloatLiteral, "2.5e+3".into())));
    }

    #[test]
    fn not_floats() {
        assert_eq!(lex_one("1..2"), Some((TokenTy::IntegerLiteral, "1".into())));
        assert_eq!(lex_one("1.foo"), Some((TokenTy::IntegerLiteral, "1".into())));
        assert_eq!(lex_one("1."), Some((TokenTy::IntegerLiteral, "1".into())));
        assert_eq!(lex_one("1e"), Some((TokenTy::IntegerLiteral, "1".into())));
        assert_eq!(lex_one("1e+"), Some((TokenTy::IntegerLiteral, "1".into())));
    }
}
