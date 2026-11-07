//! Command line interface for wright.

use clap::{Parser, Subcommand};
use std::{io, path::PathBuf, process::ExitCode};
use wright::{
    lexer::Lexer,
    parser::{Parsed, parse_source_file},
    source_tracking::{SourceMap, SourceRef, source::Source},
};

/// The wright cli.
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None, arg_required_else_help = true)]
struct Cli {
    /// Whether the output should be only ASCII characters (default auto-detected, if `supports-unicode`
    /// crate is compiled in).
    ///
    /// This option does nothing if the `supports-unicode` crate was not enabled at compile time (in that case all
    /// output will be ASCII regardless).
    #[arg(short = 'A', long = "ascii")]
    force_ascii: bool,
    /// The subcommand passed to the wright cli.
    #[command(subcommand)]
    command: Command,
}

/// Different sub-commands that the wright cli supports.
#[derive(Subcommand, Debug)]
enum Command {
    /// Subcommand for debugging wright's source code and interpreter.
    Debug {
        #[command(subcommand)]
        command: DebugCommand,
    },

    /// Check a source file for syntax errors, printing any diagnostics.
    Check {
        /// A file of wright source code.
        file: PathBuf,
    },

    /// Subcommand for showing information about this version of wright.
    Show {
        #[command(subcommand)]
        command: ShowCommand,
    },
}

/// Different sub-commands that the debug sub-command supports.
#[derive(Subcommand, Debug)]
enum DebugCommand {
    /// Debug the tokens/lexemes for a source file.
    Tokens {
        /// A file of wright source code.
        file: PathBuf,
        // /// Pretty print the source code with the tokens lined under them.
        // /// If not used, a list of tokens will be printed with their metadata.
        // #[arg(short, long)]
        // pretty: bool,
    },

    /// Print the lossless concrete syntax tree for a source file (and any diagnostics).
    Cst {
        /// A file of wright source code.
        file: PathBuf,
    },

    /// Print the abstract syntax tree for a source file (and any diagnostics).
    Ast {
        /// A file of wright source code.
        file: PathBuf,
    },
}

/// Different subcommands that can be used to get info about a copy of the wright CLI/compiler/etc.
#[derive(Subcommand, Debug)]
enum ShowCommand {
    /// Get the version string of this copy of the wright compiler.
    Version,

    /// Get the full list of feature names/strings that were enabled when this copy of wright was compiled.
    Features,
}

/// Load and parse a file, printing any diagnostics. Returns the map the file was loaded into and the parse result.
fn parse_file(file: PathBuf) -> io::Result<(SourceMap, Parsed<wright::ast::SourceFile>)> {
    let source_map: SourceMap = SourceMap::new();
    let source_ref: SourceRef = source_map.add(Source::new_mapped_or_read(file)?);
    let parsed = parse_source_file(source_ref);

    for diagnostic in &parsed.diagnostics {
        diagnostic.print(&source_map).map_err(io::Error::other)?;
    }

    Ok((source_map, parsed))
}

fn main() -> io::Result<ExitCode> {
    // Parse the command line arguments.
    let cli: Cli = Cli::parse();

    #[cfg(feature = "supports-unicode")]
    {
        wright::terminal_interface::supports_unicode::set_force_ascii(cli.force_ascii);
    }

    match cli.command {
        // Print all the tokens for a given file.
        Command::Debug {
            command: DebugCommand::Tokens { file },
        } => {
            let source_map: SourceMap = SourceMap::new();
            // Add the given file to the file map.
            let source_ref: SourceRef = source_map.add(Source::new_mapped_or_read(file)?);
            // Make a lexer over the entirety of the given file.
            let lexer: Lexer = Lexer::new(source_ref);
            // Get all the tokens from the lexer and print them each.
            for token in lexer {
                println!("{token}");
            }
        }

        Command::Debug {
            command: DebugCommand::Cst { file },
        } => {
            let (_, parsed) = parse_file(file)?;
            print!("{}", parsed.syntax_tree);
            return Ok(exit_code(&parsed));
        }

        Command::Debug {
            command: DebugCommand::Ast { file },
        } => {
            let (_, parsed) = parse_file(file)?;
            println!("{:#?}", parsed.ast);
            return Ok(exit_code(&parsed));
        }

        Command::Check { file } => {
            let (_, parsed) = parse_file(file)?;

            if !parsed.has_errors() {
                println!("no errors found");
            }

            return Ok(exit_code(&parsed));
        }

        Command::Show {
            command: ShowCommand::Version,
        } => {
            println!("wright {}", wright::build_info::PKG_VERSION);
        }

        Command::Show {
            command: ShowCommand::Features,
        } => {
            for feature in wright::build_info::FEATURES {
                println!("{feature}");
            }
        }
    }

    Ok(ExitCode::SUCCESS)
}

/// Get the exit code to use after parsing -- failure if there were any errors.
fn exit_code<T>(parsed: &Parsed<T>) -> ExitCode {
    if parsed.has_errors() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
