mod error;
mod execute;
use anyhow::Context;
use clap::{Arg, Command};
use prometheus_http_query::{RuleKind, TargetState};
use std::env;

/// The main function authenticates the user and then passes the
/// remainder of the processing application flow to the `run` function.
/// Wrapping the remaining logic in another function is necessary to
/// be able to handle errors properly and hand over the user context
/// that is created early on.
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), anyhow::Error> {
    // Build the command and subcommand tree using the builder
    // API from clap.
    let command = clap::command!()
        .version(clap::crate_version!())
        .long_about(clap::crate_description!())
        .no_binary_name(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new("instant-query")
                .about("Evaluate an instant query at a single point in time")
                .arg(
                    Arg::new("query")
                        .help("Prometheus expression query string (when this is omitted the query is read from stdin)")
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                )
                .arg(
                    Arg::new("time")
                        .long("time")
                        .help("Evaluation timestamp (UNIX timestamp in seconds)")
                        .value_parser(clap::value_parser!(i64))
                )
                .arg(
                    Arg::new("timeout")
                        .long("timeout")
                        .help("Evaluation timeout (defaults to and is capped by the value of server's -query.timeout flag)")
                        .value_parser(clap::value_parser!(i64))
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("range-query")
                .about("Evaluate a range query over a range of time")
                .arg(
                    Arg::new("query")
                        .help("Prometheus expression query string (when this is omitted the query is read from stdin)")
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                )
                .arg(
                    Arg::new("start")
                        .long("start")
                        .help("Start timestamp (UNIX timestamp in seconds)")
                        .value_parser(clap::value_parser!(i64))
                        .required(true)
                )
                .arg(
                    Arg::new("end")
                        .long("end")
                        .help("End timestamp (UNIX timestamp in seconds)")
                        .value_parser(clap::value_parser!(i64))
                        .required(true)
                )
                .arg(
                    Arg::new("step")
                        .long("step")
                        .help("Query resolution step width in float number of seconds")
                        .value_parser(clap::value_parser!(f64))
                        .required(true)
                )
                .arg(
                    Arg::new("timeout")
                        .long("timeout")
                        .help("Evaluation timeout (defaults to and is capped by the value of server's -query.timeout flag)")
                        .value_parser(clap::value_parser!(i64))
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("rules")
                .about("Get recording and/or alerting rules")
                .arg(
                    Arg::new("type")
                        .long("type")
                        .help("Return only the alerting rules ('alert') or the recording rules ('record')")
                        .value_parser(clap::value_parser!(RuleKind)),
                )
                .arg(
                    Arg::new("rule-name")
                        .long("rule-name")
                        .help("Only return rules with the given rule name (can be set repeatedly)")
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                        .action(clap::ArgAction::Append)
                )
                .arg(
                    Arg::new("rule-group")
                        .long("rule-group")
                        .help("Only return rules with the given rule group name (can be set repeatedly)")
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                        .action(clap::ArgAction::Append)
                )
                .arg(
                    Arg::new("file")
                        .long("file")
                        .help("Only return rules with the given file path (can be set repeatedly)")
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                        .action(clap::ArgAction::Append)
                )
                .arg(
                    Arg::new("exclude-alerts")
                        .long("exclude-alerts")
                        .help("Only return rules, but not active alerts")
                        .action(clap::ArgAction::SetTrue)
                )
                .arg(
                    Arg::new("match")
                        .long("match")
                        .help("Only return rules that have configured labels that satisfy the label selectors")
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                        .action(clap::ArgAction::Append)
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("targets")
                .about("Get current state of target discovery")
                .arg(
                    Arg::new("state")
                        .long("state")
                        .help("Filter by active or dropped targets")
                        .value_parser(clap::value_parser!(TargetState)),
                )
                .arg(
                    Arg::new("scrape-pool")
                        .long("scrape-pool")
                        .help("Filter by scrape pool name")
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("series")
                .about("Fetch time series that match a certain label set")
                .arg(
                    Arg::new("match")
                        .long("match")
                        .help("Add series selector that selects the series to return (can be set repeatedly)")
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                        .action(clap::ArgAction::Append)
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("label-names")
                .about("Get list of label names")
                .arg(
                    Arg::new("match")
                        .long("match")
                        .help("Add series selector that selects the series from which to read label names (can be set repeatedly)")
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                        .action(clap::ArgAction::Append)
                )
                .arg(
                    Arg::new("start")
                        .long("start")
                        .help("Start timestamp (UNIX timestamp in seconds)")
                        .value_parser(clap::value_parser!(i64))
                )
                .arg(
                    Arg::new("end")
                        .long("end")
                        .help("End timestamp (UNIX timestamp in seconds)")
                        .value_parser(clap::value_parser!(i64))
                )
                .arg(
                    Arg::new("limit")
                        .long("limit")
                        .help("Maximum number of returned series")
                        .value_parser(clap::value_parser!(i64))
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("label-values")
                .about("Get list of label values for a provided label name")
                .arg(
                    Arg::new("label-name")
                        .help("The label name from which to read label values")
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                        .required(true)
                )
                .arg(
                    Arg::new("match")
                        .long("match")
                        .help("Add series selector that selects the series from which to read label values (can be set repeatedly)")
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                        .action(clap::ArgAction::Append)
                )
                .arg(
                    Arg::new("start")
                        .long("start")
                        .help("Start timestamp (UNIX timestamp in seconds)")
                        .value_parser(clap::value_parser!(i64))
                )
                .arg(
                    Arg::new("end")
                        .long("end")
                        .help("End timestamp (UNIX timestamp in seconds)")
                        .value_parser(clap::value_parser!(i64))
                )
                .arg(
                    Arg::new("limit")
                        .long("limit")
                        .help("Maximum number of returned series")
                        .value_parser(clap::value_parser!(i64))
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("target-metadata")
                .about("Fetch metadata about metrics currently scraped from targets")
                .arg(
                    Arg::new("match-target")
                        .long("match-target")
                        .help("Set label selectors that match targets by their label sets")
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                )
                .arg(
                    Arg::new("metric")
                        .long("metric")
                        .help("Filter which metric name to retrieve metadata for")
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                )
                .arg(
                    Arg::new("limit")
                        .long("limit")
                        .help("Maximum number of targets to match")
                        .value_parser(clap::value_parser!(i64))
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("metric-metadata")
                .about("Fetch metadata about metrics currently scraped from targets (without target information)")
                .arg(
                    Arg::new("metric")
                        .long("metric")
                        .help("Filter which metric name to retrieve metadata for")
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                )
                .arg(
                    Arg::new("limit")
                        .long("limit")
                        .help("Maximum number of metrics to return")
                        .value_parser(clap::value_parser!(i64))
                )
                .arg(
                    Arg::new("limit-per-metric")
                        .long("limit-per-metric")
                        .help("Maximum number of metadata to return per metric")
                        .value_parser(clap::value_parser!(i64))
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("alerts")
                .about("Get a list of active alerts")
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("alertmanagers")
                .about("Get an overview of the current state of Prometheus alertmanager discovery")
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("flags")
                .about("Get flag values that Prometheus was configured with")
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("runtime-information")
                .about("Get various runtime information properties about the Prometheus server")
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("build-information")
                .about("Get various build information properties about the Prometheus server")
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("tsdb-statistics")
                .about("Get various cardinality statistics about the Prometheus TSDB")
                .arg(
                    Arg::new("limit")
                        .long("limit")
                        .help("Maximum number of returned items for each set of statistics")
                        .value_parser(clap::value_parser!(i64))
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("wal-replay-statistics")
                .about("Get information about the WAL replay")
                .arg(
                    Arg::new("json")
                        .long("json")
                        .help("Print raw JSON instead of human readable output")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("is-healthy")
                .about("Check Prometheus server health")
        )
        .subcommand(
            Command::new("is-ready")
                .about("Check Prometheus server ability to server traffic")
        );

    // OpenSSH's ForceCommand is used to execute the application.
    // In this context the application is not really called with
    // the arguments that were supplied by the user. Instead the
    // arguments are moved to this environment variable. The
    // variable can then be read by the application to determine
    // if the command can be executed safely.
    // In our case all arguments from the command line are passed
    // to the clap parser for validation.
    let original_command = {
        let var = "SSH_ORIGINAL_COMMAND";

        std::env::var(var)
            .context(format!(
                "failed to read command supplied by the user from environment variable `{}`",
                var
            ))
            .context(error::UserError::new("no command was supplied".to_string()))?
    };

    // Split the command line passed to the application by
    // ForceCommand into separate tokens, mimicking shell-escaping
    // and considering quoted, multi-word arguments.
    let words =
        shlex::split(&original_command).ok_or(anyhow::anyhow!(error::UserError::new(format!(
            "failed to parse arguments from command `{}` in a POSIX-like manner, e.g. due to wrong quoting",
            original_command
        ))))?;

    // Let clap parse the command line arguments and panic when
    // it fails. This is fine at this stage where the lock does
    // not exist yet and no cleanup is needed on failure.
    let matches = command.clone().get_matches_from(words);

    match matches.subcommand() {
        Some(("instant-query", sub_m)) => execute::get_instant_query(sub_m)
            .await
            .context("failed to evaluate instant query")?,
        Some(("range-query", sub_m)) => execute::get_range_query(sub_m)
            .await
            .context("failed to evaluate range query")?,
        Some(("rules", sub_m)) => execute::get_rules(sub_m)
            .await
            .context("failed to retrieve rules")?,
        Some(("targets", sub_m)) => execute::get_targets(sub_m)
            .await
            .context("failed to retrieve targets")?,
        Some(("series", sub_m)) => execute::get_series(sub_m)
            .await
            .context("failed to retrieve series")?,
        Some(("target-metadata", sub_m)) => execute::get_target_metadata(sub_m)
            .await
            .context("failed to retrieve target metadata")?,
        Some(("metric-metadata", sub_m)) => execute::get_metric_metadata(sub_m)
            .await
            .context("failed to retrieve metric metadata")?,
        Some(("label-names", sub_m)) => execute::get_label_names(sub_m)
            .await
            .context("failed to retrieve label names")?,
        Some(("label-values", sub_m)) => execute::get_label_values(sub_m)
            .await
            .context("failed to retrieve label values")?,
        Some(("alerts", sub_m)) => execute::get_alerts(sub_m)
            .await
            .context("failed to retrieve alerts")?,
        Some(("alertmanagers", sub_m)) => execute::get_alertmanagers(sub_m)
            .await
            .context("failed to retrieve alertmanagers")?,
        Some(("flags", sub_m)) => execute::get_flags(sub_m)
            .await
            .context("failed to retrieve flag values")?,
        Some(("runtime-information", sub_m)) => execute::get_runtime_information(sub_m)
            .await
            .context("failed to retrieve runtime information properties")?,
        Some(("build-information", sub_m)) => execute::get_build_information(sub_m)
            .await
            .context("failed to retrieve build information properties")?,
        Some(("tsdb-statistics", sub_m)) => execute::get_tsdb_statistics(sub_m)
            .await
            .context("failed to retrieve TSDB statistics")?,
        Some(("wal-replay-statistics", sub_m)) => {
            execute::get_wal_replay_statistics(sub_m)
                .await
                .context("failed to retrieve WAL replay statistics")?
        }
        /*
            Some(("is-healthy", _)) => Endpoint::IsHealthy,
        Some(("is-ready", _)) => Endpoint::IsReady,
        */
        _ => unreachable!(),
    };

    Ok(())
}
