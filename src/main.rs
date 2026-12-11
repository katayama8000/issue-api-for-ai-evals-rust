use std::{env, ffi::OsString, net::Ipv4Addr, path::PathBuf, process::ExitCode};

use rusqlite::Connection;

const SEED: &str = include_str!("../fixtures/seed.sql");
const USAGE: &str = "Usage: cargo run -- [--rest | --graphql | --issue-bundle]\n\n\
    --rest      Start REST on port 3000 (default)\n\
    --graphql   Start GraphQL on port 3001\n\
    --issue-bundle   Start the issue bundle API on port 3002";

enum Mode {
    Rest,
    Graphql,
    IssueBundle,
}

enum Command {
    Serve(Mode),
    Help,
}

fn parse(args: &[OsString]) -> Result<Command, &'static str> {
    match args {
        [] => Ok(Command::Serve(Mode::Rest)),
        [arg] if arg == "--rest" => Ok(Command::Serve(Mode::Rest)),
        [arg] if arg == "--graphql" => Ok(Command::Serve(Mode::Graphql)),
        [arg] if arg == "--issue-bundle" => Ok(Command::Serve(Mode::IssueBundle)),
        [arg] if arg == "--help" || arg == "-h" => Ok(Command::Help),
        _ => Err("Choose exactly one of --rest, --graphql, or --issue-bundle."),
    }
}

async fn serve(mode: Mode) -> Result<(), Box<dyn std::error::Error>> {
    let path = env::var_os("ISSUE_DB_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("issues.sqlite"));
    let (name, default_port, endpoint, app): (_, _, _, fn(PathBuf) -> axum::Router) = match mode {
        Mode::Rest => ("REST", 3000, "/issues", issue_api_rest::app),
        Mode::Graphql => ("GraphQL", 3001, "/graphql", issue_api_graphql::app),
        Mode::IssueBundle => ("Issue Bundle", 3002, "/issues", issue_api_bundle::app),
    };
    let port = match env::var("PORT") {
        Ok(value) => value.parse()?,
        Err(env::VarError::NotPresent) => default_port,
        Err(error) => return Err(error.into()),
    };
    Connection::open(&path)?.execute_batch(SEED)?;
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    eprintln!(
        "{name} listening on http://{}{endpoint}",
        listener.local_addr()?
    );
    axum::serve(listener, app(path)).await?;
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    match parse(&env::args_os().skip(1).collect::<Vec<_>>()) {
        Ok(Command::Help) => println!("{USAGE}"),
        Ok(Command::Serve(mode)) => {
            if let Err(error) = serve(mode).await {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        }
        Err(error) => {
            eprintln!("{error}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}
