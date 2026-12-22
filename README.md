# c2rs

`c2rs` translates a supported subset of C source code into Rust source code.

## Build and run

```sh
cargo build --release
c2rs input.c -o output.rs
```

The input may be omitted to read C source from standard input. The generated
Rust is written to standard output unless `-o` or `--output` is provided.

```sh
cat input.c | cargo run -- -o output.rs
cargo run -- input.c > output.rs
```

Use `c2rs --help` for command-line options.

## Supported language features

- Integer, floating-point, character, boolean, and void function types
- Local and global variable declarations, including comma-separated names
- Integer and floating-point arithmetic, comparisons, logical operators,
  assignment, and increment/decrement
- Single-level pointers, address-of (`&`), and dereference (`*`); `char *`
  initialized from a string literal is translated as a Rust string slice
- `if` / `else if` / `else`, `while`, and `for` statements
- `break`, `continue`, and `return`
- `printf`, `puts`, and `putchar` output calls
- Line comments and block comments

This is a small source-to-source compiler, not a complete C implementation.
Pointer declarations currently support one level; pointer-to-pointer types and
full C pointer semantics are not implemented. `char *` string slices cannot be
used for pointer arithmetic or mutable character buffers.
Unsupported C syntax is reported with a lexer or parser error.
