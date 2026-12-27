//! The fixture MCP server (see `microprotocol_testkit::mcp_fixture`): stdio,
//! newline-delimited JSON-RPC, until stdin ends (unless `--ignore-eof`).

use microprotocol_testkit::mcp_fixture::{serve, Options};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match Options::from_args(&args) {
        Ok(opts) => opts,
        Err(e) => {
            eprintln!("mcp-fixture-server: {e}");
            std::process::exit(2);
        }
    };
    if opts.ignore_sigterm {
        // SAFETY: SIG_IGN is a valid disposition, and nothing else here touches signals
        unsafe {
            libc::signal(libc::SIGTERM, libc::SIG_IGN);
        }
    }
    serve(opts, std::io::stdin().lock(), std::io::stdout());
}
