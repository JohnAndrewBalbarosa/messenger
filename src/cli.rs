use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    version,
    about = "Headless Messenger at housing workflows; explicit approval bago mag-send."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Housing collection, import, at evidence-based comparison.
    Housing {
        #[command(subcommand)]
        command: HousingCommand,
    },
    /// Persistent draft/approval/sending; walang automatic outreach.
    Inquiry {
        #[command(subcommand)]
        command: InquiryCommand,
    },
    /// Direct text sa allowlisted chat; preview lang kapag walang --confirm-send.
    Message {
        #[command(subcommand)]
        command: MessageCommand,
    },
    /// Mag-manual login sa dedicated Chrome profile; hindi headless.
    Login,
    /// Basahin ang allowed chats nang headless; posibleng mag-trigger ng Seen.
    Scan,
    /// Ilista ang bounded recent/rendered chats; private ang output.
    Chats {
        #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u32).range(1..=100))]
        limit: u32,
    },
    /// Hanapin ang conversations gamit ang Messenger search UI, hindi message composer.
    Search {
        #[arg(long, value_parser = search_query)]
        query: String,
        /// Buksan ang numbered matching conversation para ma-resolve ang tunay na URL; maaaring Seen.
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=20))]
        open_result: Option<u32>,
        #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..=100))]
        limit: u32,
    },
    /// Basahin ang bounded rendered history ng isang explicitly selected chat.
    History {
        #[arg(long, value_parser = crate::config::canonical_thread)]
        chat: String,
        #[arg(long, default_value_t = 300, value_parser = clap::value_parser!(u32).range(1..=1000))]
        max_messages: u32,
    },
    /// Pamahalaan ang explicit chat allowlist.
    Allow {
        #[command(subcommand)]
        command: AllowCommand,
    },
    /// Suriin ang local message JSON; walang browser o network.
    Analyze {
        #[arg(long)]
        input: PathBuf,
    },
}

#[derive(Subcommand)]
pub enum HousingCommand {
    /// Collect bounded rendered posts from one explicitly selected source, headless only.
    Collect {
        #[arg(long, value_parser = crate::housing::listing::collection_source)]
        source: String,
        #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u32).range(1..=100))]
        max_posts: u32,
        /// Acknowledge that you have permission for this automated collection.
        #[arg(long, required = true)]
        acknowledge_platform_permission: bool,
    },
    /// Import explicitly provided local listing evidence; no browser.
    Import {
        #[arg(long)]
        input: PathBuf,
    },
    /// Bounded keyword/budget comparison; no fabricated commute estimates.
    Shortlist {
        #[arg(long, default_value = "Eastwood", value_parser = search_query)]
        location: String,
        #[arg(long, value_parser = clap::value_parser!(u64).range(1..=1_000_000))]
        max_rent: Option<u64>,
    },
}

#[derive(Subcommand)]
pub enum InquiryCommand {
    /// Create an immutable draft; exact thread selection is required, no automatic contact guessing.
    Prepare {
        #[arg(long)]
        account_id: String,
        #[arg(long)]
        search_id: String,
        #[arg(long)]
        listing_id: String,
        #[arg(long, value_parser = crate::config::canonical_thread)]
        chat: String,
        #[arg(long, default_value = "initial")]
        purpose: String,
        #[arg(long)]
        message_file: Option<PathBuf>,
        #[arg(long, default_value = "Eastwood", value_parser = search_query)]
        destination: String,
    },
    /// Show private draft, exact payload fingerprint, status, and receipt.
    Show {
        #[arg(long)]
        id: String,
    },
    /// Read bounded replies headlessly; sender identity and extracted facts still need review.
    Replies {
        #[arg(long)]
        id: String,
    },
    /// Approve the reviewed immutable payload locally; does not send.
    Approve {
        #[arg(long)]
        id: String,
        #[arg(long)]
        fingerprint: String,
        #[arg(long, default_value_t = 900, value_parser = clap::value_parser!(u64).range(60..=3600))]
        ttl: u64,
    },
    /// Execute one approved headless send. Ambiguous outcomes are never retried automatically.
    Send {
        #[arg(long)]
        id: String,
        #[arg(long)]
        fingerprint: String,
        #[arg(long, required = true)]
        confirm_send: bool,
    },
    /// Resolve an uncertain attempt after manual conversation review; cannot reset for resend.
    Reconcile {
        #[arg(long)]
        id: String,
        #[arg(long, value_parser = ["sent", "cancelled"])]
        outcome: String,
        #[arg(long)]
        evidence_file: PathBuf,
    },
    Cancel {
        #[arg(long)]
        id: String,
    },
}

#[derive(Subcommand)]
pub enum MessageCommand {
    /// Preview, o i-send nang headless ang eksaktong text sa isang allowlisted chat. Walang automatic retry.
    Send {
        /// Numeric Facebook user ID ng naka-login na dedicated profile (hindi password o cookie).
        #[arg(long)]
        account_id: String,
        /// Exact thread URL; dapat nasa `allow list`.
        #[arg(long, value_parser = crate::config::canonical_thread)]
        chat: String,
        /// Single-line text. Gamitin ang --text-file para sa multi-line.
        #[arg(
            long,
            conflicts_with = "text_file",
            required_unless_present = "text_file"
        )]
        text: Option<String>,
        /// UTF-8 text file, hanggang 4,000 bytes.
        #[arg(long)]
        text_file: Option<PathBuf>,
        /// Kung wala ito, preview lang at walang browser na bubuksan.
        #[arg(long)]
        confirm_send: bool,
    },
}

fn search_query(value: &str) -> Result<String, String> {
    let query = value.trim();
    if query.is_empty() || query.chars().count() > 100 || query.chars().any(char::is_control) {
        return Err("Kailangan ang 1–100 characters, walang control characters.".into());
    }
    Ok(query.to_owned())
}

#[derive(Subcommand)]
pub enum AllowCommand {
    /// Idagdag ang exact Messenger thread URL.
    Add { url: String },
    /// Alisin ang exact thread URL.
    Remove { url: String },
    /// Ipakita ang allowed thread URLs (private output).
    List,
}
