use clap::ArgMatches;
use prometheus_http_query::{
    alertmanagers, alerts, build_information, flags, is_server_healthy, is_server_ready,
    label_names, label_values, metric_metadata, response::Rule, rules, runtime_information, series,
    target_metadata, targets, tsdb_statistics, wal_replay_statistics, AlertState, Duration,
    RuleKind, TargetHealth, TargetState,
};
use std::{
    fmt::Write,
    io::{self, Read},
};

pub async fn get_instant_query(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let query = match matches.get_one::<String>("query") {
        Some(q) => q.to_string(),
        None => {
            let mut input = String::new();
            io::stdin().read_to_string(&mut input)?;
            input
        }
    };

    let mut builder = prometheus_http_query::query("http://localhost:9090", &query)?;

    if let Some(time) = matches.get_one::<i64>("time") {
        builder = builder.time(*time);
    }

    if let Some(timeout) = matches.get_one::<i64>("timeout") {
        builder = builder.timeout((*timeout).into());
    }

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let mut output = String::new();

                let (data, _) = response.into_inner();

                if let Ok(list) = data.into_vector() {
                    for vector in list {
                        let (mut labels, sample) = vector.into_inner();

                        if let Some(name) = labels.remove("__name__") {
                            write!(&mut output, "{}", name)?;
                        }

                        let total = labels.len();

                        if total > 0 {
                            write!(&mut output, "{{")?;

                            let mut sorted_keys = labels.keys().cloned().collect::<Vec<String>>();
                            sorted_keys.sort();

                            for (idx, key) in sorted_keys.into_iter().enumerate() {
                                if idx > 0 && idx < total {
                                    write!(&mut output, ",")?;
                                }

                                if let Some(value) = labels.remove(&key) {
                                    write!(&mut output, "{}=\"{}\"", key, value)?;
                                }
                            }

                            write!(&mut output, "}}")?;
                        }

                        write!(&mut output, " \x1B[1;30m{}\x1B[0m", sample.value())?;

                        writeln!(&mut output)?;
                    }
                }

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_range_query(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let query = match matches.get_one::<String>("query") {
        Some(q) => q.to_string(),
        None => {
            let mut input = String::new();
            io::stdin().read_to_string(&mut input)?;
            input
        }
    };

    let start = matches.get_one::<i64>("start").unwrap();
    let end = matches.get_one::<i64>("end").unwrap();
    let step = matches.get_one::<f64>("step").unwrap();

    let mut builder =
        prometheus_http_query::query_range("http://localhost:9090", &query, *start, *end, *step)?;

    if let Some(timeout) = matches.get_one::<i64>("timeout") {
        builder = builder.timeout((*timeout).into());
    }

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let mut output = String::new();

                let (data, _) = response.into_inner();

                if let Ok(list) = data.into_matrix() {
                    for vector in list {
                        let (mut labels, samples) = vector.into_inner();

                        if let Some(name) = labels.remove("__name__") {
                            write!(&mut output, "{}", name)?;
                        }

                        let total = labels.len();

                        if total > 0 {
                            write!(&mut output, "{{")?;

                            let mut sorted_keys = labels.keys().cloned().collect::<Vec<String>>();
                            sorted_keys.sort();

                            for (idx, key) in sorted_keys.into_iter().enumerate() {
                                if idx > 0 && idx < total {
                                    write!(&mut output, ",")?;
                                }

                                if let Some(value) = labels.remove(&key) {
                                    write!(&mut output, "{}=\"{}\"", key, value)?;
                                }
                            }

                            write!(&mut output, "}}")?;
                        }

                        writeln!(&mut output)?;

                        let padding = samples.len().to_string().len();

                        for (idx, sample) in samples.into_iter().enumerate() {
                            write!(
                                &mut output,
                                " > \x1B[3m{1:>0$}\x1B[0m: {2} {3}",
                                padding,
                                idx,
                                sample.timestamp(),
                                sample.value()
                            )?;
                            writeln!(&mut output)?;
                        }
                    }
                }

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_rules(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let mut builder = rules("http://localhost:9090")?;

    if let Some(kind) = matches.get_one::<RuleKind>("type") {
        builder = builder.kind(*kind);
    }

    if let Some(rule_names) = matches.get_many::<String>("rule-name") {
        builder = builder.rule_names(rule_names);
    }

    if let Some(rule_groups) = matches.get_many::<String>("rule-group") {
        builder = builder.rule_groups(rule_groups);
    }

    if let Some(files) = matches.get_many::<String>("file") {
        builder = builder.files(files);
    }

    if matches.get_flag("exclude-alerts") {
        builder = builder.exclude_alerts(true);
    }

    if let Some(match_) = matches.get_many::<String>("match") {
        builder = builder.match_many(match_);
    }

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let mut output = String::new();

                let format_description = time::format_description::parse(
                    "[year]-[month]-[day] [hour]:[minute]:[second]",
                )?;

                for rule_group in response {
                    println!("{:?}", Duration::from(rule_group.evaluation_time()));

                    write!(
                        &mut output,
                        "\x1B[1mFILE\x1B[0m: {} > \x1B[1mGROUP\x1B[0m: {}; \x1B[1mLAST EVALUATION\x1B[0m: {} ({})",
                        rule_group.file(),
                        rule_group.name(),
                        rule_group.last_evaluation().format(&format_description)?,
                        Duration::from(rule_group.evaluation_time()),
                    )?;
                    writeln!(&mut output)?;

                    for (rule_idx, rule) in rule_group.rules().into_iter().enumerate() {
                        match rule {
                            Rule::Alerting(rule) => {
                                write!(
                                    &mut output,
                                    " > \x1B[3mRule #{} (alerting):\x1B[0m",
                                    rule_idx
                                )?;
                                writeln!(&mut output)?;

                                write!(&mut output, "   \x1B[1mNAME\x1B[0m: {}", rule.name(),)?;
                                writeln!(&mut output)?;

                                write!(&mut output, "   \x1B[1mQUERY\x1B[0m: {}", rule.query())?;
                                writeln!(&mut output)?;

                                write!(
                                    &mut output,
                                    "   \x1B[1mWAIT FOR\x1B[0m: {}",
                                    Duration::from(rule.duration())
                                )?;
                                writeln!(&mut output)?;

                                write!(
                                    &mut output,
                                    "   \x1B[1mKEEP FIRING FOR\x1B[0m: {}",
                                    Duration::from(rule.keep_firing_for())
                                )?;
                                writeln!(&mut output)?;

                                if !rule.labels().is_empty() {
                                    write!(&mut output, "   \x1B[1mLABELS\x1B[0m")?;
                                    writeln!(&mut output)?;

                                    let mut sorted_keys =
                                        rule.labels().keys().cloned().collect::<Vec<String>>();
                                    sorted_keys.sort();

                                    for key in sorted_keys {
                                        let value = rule.labels().get(&key).unwrap();

                                        write!(&mut output, "     {}: {}", key, value)?;
                                        writeln!(&mut output)?;
                                    }
                                }

                                if !rule.annotations().is_empty() {
                                    write!(&mut output, "   \x1B[1mANNOTATIONS\x1B[0m")?;
                                    writeln!(&mut output)?;

                                    let mut sorted_keys =
                                        rule.annotations().keys().cloned().collect::<Vec<String>>();
                                    sorted_keys.sort();

                                    for key in sorted_keys {
                                        let value = rule.annotations().get(&key).unwrap();

                                        write!(&mut output, "     {}: {}", key, value)?;
                                        writeln!(&mut output)?;
                                    }
                                }

                                if !rule.alerts().is_empty() {
                                    write!(&mut output, "   \x1B[1mALERTS\x1B[0m")?;
                                    writeln!(&mut output)?;
                                }

                                for (alert_idx, alert) in rule.alerts().iter().enumerate() {
                                    write!(
                                        &mut output,
                                        "    > \x1B[3mAlert #{}:\x1B[0m",
                                        alert_idx
                                    )?;
                                    writeln!(&mut output)?;

                                    output.push_str("      ");
                                    match alert.state() {
                                        AlertState::Inactive => {
                                            write!(
                                                &mut output,
                                                "{}",
                                                alert.state().to_string().to_uppercase(),
                                            )?;
                                        }
                                        AlertState::Pending => {
                                            write!(
                                                &mut output,
                                                "\x1B[0;33m{}\x1B[0m",
                                                alert.state().to_string().to_uppercase(),
                                            )?;
                                        }
                                        AlertState::Firing => {
                                            write!(
                                                &mut output,
                                                "\x1B[0;37;41m{}\x1B[0m",
                                                alert.state().to_string().to_uppercase(),
                                            )?;
                                        }
                                    }
                                    write!(
                                        &mut output,
                                        " since {}",
                                        alert.active_at().format(&format_description)?
                                    )?;
                                    write!(
                                        &mut output,
                                        " => \x1B[1mVALUE\x1B[0m: {}",
                                        alert.value()
                                    )?;
                                    writeln!(&mut output)?;

                                    if !alert.labels().is_empty() {
                                        write!(&mut output, "      \x1B[1mLABELS\x1B[0m")?;
                                        writeln!(&mut output)?;

                                        let mut sorted_keys =
                                            alert.labels().keys().cloned().collect::<Vec<String>>();
                                        sorted_keys.sort();

                                        for key in sorted_keys {
                                            let value = alert.labels().get(&key).unwrap();

                                            write!(&mut output, "        {}: {}", key, value)?;
                                            writeln!(&mut output)?;
                                        }
                                    }

                                    if !alert.annotations().is_empty() {
                                        write!(&mut output, "      \x1B[1mANNOTATIONS\x1B[0m")?;
                                        writeln!(&mut output)?;

                                        let mut sorted_keys = alert
                                            .annotations()
                                            .keys()
                                            .cloned()
                                            .collect::<Vec<String>>();
                                        sorted_keys.sort();

                                        for key in sorted_keys {
                                            let value = alert.annotations().get(&key).unwrap();

                                            write!(&mut output, "        {}: {}", key, value)?;
                                            writeln!(&mut output)?;
                                        }
                                    }
                                }
                            }
                            Rule::Recording(rule) => {
                                write!(
                                    &mut output,
                                    " > \x1B[3mRule #{} (recording):\x1B[0m",
                                    rule_idx
                                )?;
                                writeln!(&mut output)?;

                                write!(&mut output, "   \x1B[1mNAME\x1B[0m: {}", rule.name(),)?;
                                writeln!(&mut output)?;

                                write!(&mut output, "   \x1B[1mQUERY\x1B[0m: {}", rule.query())?;
                                writeln!(&mut output)?;

                                if let Some(labels) = rule.labels() {
                                    if !labels.is_empty() {
                                        write!(&mut output, "   \x1B[1mLABELS\x1B[0m")?;
                                        writeln!(&mut output)?;

                                        let mut sorted_keys =
                                            labels.keys().cloned().collect::<Vec<String>>();
                                        sorted_keys.sort();

                                        for key in sorted_keys {
                                            let value = labels.get(&key).unwrap();

                                            write!(&mut output, "     {}: {}", key, value)?;
                                            writeln!(&mut output)?;
                                        }
                                    }
                                }
                            }
                        }
                    }

                    writeln!(&mut output)?;
                }

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_targets(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let mut builder = targets("http://localhost:9090")?;

    if let Some(state) = matches.get_one::<TargetState>("state") {
        builder = builder.state(*state);
    }

    if let Some(scrape_pool) = matches.get_one::<String>("scrape-pool") {
        builder = builder.scrape_pool(scrape_pool);
    }

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let format_description = time::format_description::parse(
                    "[year]-[month]-[day] [hour]:[minute]:[second]",
                )?;

                let mut output = String::new();

                if !response.active().is_empty() {
                    write!(&mut output, "\x1B[1mACTIVE TARGETS\x1B[0m > ",)?;

                    let up_count = response
                        .active()
                        .iter()
                        .filter(|t| t.health().is_up())
                        .count();

                    let total = response.active().len();

                    if up_count == total {
                        write!(
                            &mut output,
                            "\x1B[0;1;37;42m{}/{} UP\x1B[0m",
                            up_count, total
                        )?;
                    } else {
                        write!(
                            &mut output,
                            "\x1B[0;1;37;41m{}/{} UP\x1B[0m",
                            up_count, total
                        )?;
                    }

                    writeln!(&mut output)?;
                    writeln!(&mut output)?;

                    for target in response.active() {
                        match target.health() {
                            TargetHealth::Up => write!(&mut output, "> \x1B[0;1;37;42mUP\x1B[0m")?,
                            TargetHealth::Down => {
                                write!(&mut output, "> \x1B[0;1;37;41mDOWN\x1B[0m")?
                            }
                            TargetHealth::Unknown => {
                                write!(&mut output, "> \x1B[0;1;37;43mUNKNOWN\x1B[0m")?
                            }
                        }

                        write!(&mut output, " {}", target.global_url())?;

                        writeln!(&mut output)?;

                        write!(
                            &mut output,
                            "  \x1B[1mLAST EVALUATION\x1B[0m: {} ({})",
                            target.last_scrape().format(&format_description)?,
                            Duration::from(target.last_scrape_duration())
                        )?;
                        writeln!(&mut output)?;

                        write!(
                            &mut output,
                            "  \x1B[1mSCRAPE POOL\x1B[0m: {} ; \x1B[1mSCRAPE INTERVAL\x1B[0m: {} ; \x1B[1mSCRAPE TIMEOUT\x1B[0m: {}",
                            target.scrape_pool(),
                            target.scrape_interval(),
                            target.scrape_timeout()
                        )?;
                        writeln!(&mut output)?;

                        if !target.labels().is_empty() {
                            write!(&mut output, "  \x1B[1mLABELS\x1B[0m")?;
                            writeln!(&mut output)?;

                            let mut sorted_keys =
                                target.labels().keys().cloned().collect::<Vec<String>>();
                            sorted_keys.sort();

                            for key in sorted_keys {
                                let value = target.labels().get(&key).unwrap();

                                write!(&mut output, "    {}: {}", key, value)?;
                                writeln!(&mut output)?;
                            }
                        }

                        writeln!(&mut output)?;
                    }
                }

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_series(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let mut builder = series("http://localhost:9090")?;

    if let Some(match_) = matches.get_many::<String>("match") {
        builder = builder.match_many(match_);
    }

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let mut output = String::new();

                for item in response {
                    let mut sorted_keys = item
                        .keys()
                        .filter(|k| *k != "__name__")
                        .cloned()
                        .collect::<Vec<String>>();
                    sorted_keys.sort();

                    let total = sorted_keys.len();

                    if let Some(value) = item.get("__name__") {
                        write!(&mut output, "{}=", value)?;
                    }

                    write!(&mut output, "{{")?;

                    for (idx, key) in sorted_keys.into_iter().enumerate() {
                        if idx > 0 && idx < total {
                            write!(&mut output, ",")?;
                        }

                        if let Some(value) = item.get(&key) {
                            write!(&mut output, "{}=\"{}\"", key, value)?;
                        }
                    }

                    write!(&mut output, "}}")?;

                    writeln!(&mut output)?;
                }

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_target_metadata(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let mut builder = target_metadata("http://localhost:9090")?;

    if let Some(match_target) = matches.get_one::<String>("match-target") {
        builder = builder.match_target(match_target);
    }

    if let Some(metric) = matches.get_one::<String>("metric") {
        builder = builder.metric(metric);
    }

    if let Some(limit) = matches.get_one::<i64>("limit") {
        builder = builder.limit(*limit);
    }

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let mut output = String::new();

                for item in response {
                    write!(&mut output, "> \x1B[0;1mTARGET\x1B[0m")?;
                    writeln!(&mut output)?;

                    let mut sorted_keys = item.target().keys().cloned().collect::<Vec<String>>();
                    sorted_keys.sort();

                    for key in sorted_keys {
                        let value = item.target().get(&key).unwrap();

                        write!(&mut output, "    {}: {}", key, value)?;
                        writeln!(&mut output)?;
                    }

                    if let Some(metric) = item.metric() {
                        write!(&mut output, "  \x1B[0;1mMETRIC:\x1B[0m {}", metric)?;
                        writeln!(&mut output)?;
                    }

                    write!(
                        &mut output,
                        "  \x1B[0;1mTYPE:\x1B[0m {}",
                        item.metric_type()
                    )?;
                    writeln!(&mut output)?;

                    write!(&mut output, "  \x1B[0;1mHELP:\x1B[0m {}", item.help())?;
                    writeln!(&mut output)?;

                    if !item.unit().is_empty() {
                        write!(&mut output, "  \x1B[0;1mUNIT:\x1B[0m {}", item.unit())?;
                        writeln!(&mut output)?;
                    }

                    writeln!(&mut output)?;
                }

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_metric_metadata(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let mut builder = metric_metadata("http://localhost:9090")?;

    if let Some(metric) = matches.get_one::<String>("metric") {
        builder = builder.metric(metric);
    }

    if let Some(limit) = matches.get_one::<i64>("limit") {
        builder = builder.limit(*limit);
    }

    if let Some(limit_per_metric) = matches.get_one::<i64>("limit-per-metric") {
        builder = builder.limit_per_metric(*limit_per_metric);
    }

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let mut output = String::new();

                let mut sorted_keys = response.keys().cloned().collect::<Vec<String>>();
                sorted_keys.sort();

                for key in sorted_keys {
                    write!(&mut output, "> \x1B[0;1mMETRIC:\x1B[0m {}", key)?;
                    writeln!(&mut output)?;

                    for (idx, item) in response.get(&key).unwrap().iter().enumerate() {
                        write!(&mut output, "  \x1B[0;2m#{}:\x1B[0m", idx)?;
                        writeln!(&mut output)?;

                        write!(
                            &mut output,
                            "    \x1B[0;1mTYPE:\x1B[0m {}",
                            item.metric_type()
                        )?;
                        writeln!(&mut output)?;

                        write!(&mut output, "    \x1B[0;1mHELP:\x1B[0m {}", item.help())?;
                        writeln!(&mut output)?;

                        if !item.unit().is_empty() {
                            write!(&mut output, "    \x1B[0;1mUNIT:\x1B[0m {}", item.unit())?;
                            writeln!(&mut output)?;
                        }

                        writeln!(&mut output)?;
                    }
                }

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_label_names(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let mut builder = label_names("http://localhost:9090")?;

    if let Some(match_) = matches.get_many::<String>("match") {
        builder = builder.match_many(match_);
    }

    if let Some(start) = matches.get_one::<i64>("start") {
        builder = builder.start(*start);
    }

    if let Some(end) = matches.get_one::<i64>("end") {
        builder = builder.end(*end);
    }

    if let Some(limit) = matches.get_one::<i64>("limit") {
        builder = builder.limit(*limit);
    }

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let mut output = String::new();

                for item in response {
                    write!(&mut output, "{}", item)?;
                    writeln!(&mut output)?;
                }

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_label_values(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let label_name = matches
        .get_one::<String>("label-name")
        .expect("`label-name` is required")
        .to_string();

    let mut builder = label_values("http://localhost:9090", &label_name)?;

    if let Some(match_) = matches.get_many::<String>("match") {
        builder = builder.match_many(match_);
    }

    if let Some(start) = matches.get_one::<i64>("start") {
        builder = builder.start(*start);
    }

    if let Some(end) = matches.get_one::<i64>("end") {
        builder = builder.end(*end);
    }

    if let Some(limit) = matches.get_one::<i64>("limit") {
        builder = builder.limit(*limit);
    }

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let mut output = String::new();

                for item in response {
                    write!(&mut output, "{}", item)?;
                    writeln!(&mut output)?;
                }

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_alerts(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let builder = alerts("http://localhost:9090")?;

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let format_description = time::format_description::parse(
                    "[year]-[month]-[day] [hour]:[minute]:[second]",
                )?;

                let mut output = String::new();

                for (idx, alert) in response.iter().enumerate() {
                    write!(&mut output, " > \x1B[3m#{}:\x1B[0m", idx)?;
                    writeln!(&mut output)?;

                    output.push_str("   ");
                    match alert.state() {
                        AlertState::Inactive => {
                            write!(&mut output, "{}", alert.state().to_string().to_uppercase(),)?;
                        }
                        AlertState::Pending => {
                            write!(
                                &mut output,
                                "\x1B[0;33m{}\x1B[0m",
                                alert.state().to_string().to_uppercase(),
                            )?;
                        }
                        AlertState::Firing => {
                            write!(
                                &mut output,
                                "\x1B[0;37;41m{}\x1B[0m",
                                alert.state().to_string().to_uppercase(),
                            )?;
                        }
                    }
                    write!(
                        &mut output,
                        " since {}",
                        alert.active_at().format(&format_description)?
                    )?;
                    write!(&mut output, " => \x1B[1mVALUE\x1B[0m: {}", alert.value())?;
                    writeln!(&mut output)?;

                    if !alert.labels().is_empty() {
                        write!(&mut output, "   \x1B[1mLABELS\x1B[0m")?;
                        writeln!(&mut output)?;

                        let mut sorted_keys =
                            alert.labels().keys().cloned().collect::<Vec<String>>();
                        sorted_keys.sort();

                        for key in sorted_keys {
                            let value = alert.labels().get(&key).unwrap();

                            write!(&mut output, "     {}: {}", key, value)?;
                            writeln!(&mut output)?;
                        }
                    }

                    if !alert.annotations().is_empty() {
                        write!(&mut output, "   \x1B[1mANNOTATIONS\x1B[0m")?;
                        writeln!(&mut output)?;

                        let mut sorted_keys =
                            alert.annotations().keys().cloned().collect::<Vec<String>>();
                        sorted_keys.sort();

                        for key in sorted_keys {
                            let value = alert.annotations().get(&key).unwrap();

                            write!(&mut output, "     {}: {}", key, value)?;
                            writeln!(&mut output)?;
                        }
                    }
                }

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_alertmanagers(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let builder = alertmanagers("http://localhost:9090")?;

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let mut output = String::new();

                if !response.active().is_empty() {
                    write!(&mut output, "\x1B[1mACTIVE\x1B[0m",)?;
                    writeln!(&mut output)?;

                    for (idx, item) in response.active().iter().enumerate() {
                        write!(&mut output, " > \x1B[0;2m#{}:\x1B[0m {}", idx, item.url())?;
                        writeln!(&mut output)?;
                    }
                }

                if !response.dropped().is_empty() {
                    write!(&mut output, "\x1B[1mDROPPED\x1B[0m",)?;
                    writeln!(&mut output)?;

                    for (idx, item) in response.active().iter().enumerate() {
                        write!(&mut output, " > \x1B[0;2m#{}:\x1B[0m {}", idx, item.url())?;
                        writeln!(&mut output)?;
                    }
                }

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_flags(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let builder = flags("http://localhost:9090")?;

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let mut output = String::new();

                if !response.is_empty() {
                    let mut sorted_keys = response.keys().cloned().collect::<Vec<String>>();
                    sorted_keys.sort();

                    for key in sorted_keys {
                        let value = response.get(&key).unwrap();

                        write!(&mut output, "{}: {}", key, value)?;
                        writeln!(&mut output)?;
                    }
                }

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_runtime_information(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let builder = runtime_information("http://localhost:9090")?;

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let mut output = String::new();

                write!(
                    &mut output,
                    "\x1B[1mSTART TIME:\x1B[0m {}",
                    response.start_time()
                )?;
                writeln!(&mut output)?;

                write!(
                    &mut output,
                    "\x1B[1mCURRENT WORKING DIRECTORY:\x1B[0m {}",
                    response.cwd()
                )?;
                writeln!(&mut output)?;

                write!(
                    &mut output,
                    "\x1B[1mRELOAD CONFIG SUCCESS:\x1B[0m {}",
                    response.reload_config_success()
                )?;
                writeln!(&mut output)?;

                write!(
                    &mut output,
                    "\x1B[1mLAST CONFIG TIME:\x1B[0m {}",
                    response.last_config_time()
                )?;
                writeln!(&mut output)?;

                write!(
                    &mut output,
                    "\x1B[1mCORRUPTION COUNT:\x1B[0m {}",
                    response.corruption_count()
                )?;
                writeln!(&mut output)?;

                write!(
                    &mut output,
                    "\x1B[1mGOROUTINE COUNT:\x1B[0m {}",
                    response.corruption_count()
                )?;
                writeln!(&mut output)?;

                write!(
                    &mut output,
                    "\x1B[1mGO MAX PROCS:\x1B[0m {}",
                    response.go_max_procs()
                )?;
                writeln!(&mut output)?;

                write!(&mut output, "\x1B[1mGO GC:\x1B[0m {}", response.go_gc())?;
                writeln!(&mut output)?;

                write!(
                    &mut output,
                    "\x1B[1mGO DEBUG:\x1B[0m {}",
                    response.go_debug()
                )?;
                writeln!(&mut output)?;

                write!(
                    &mut output,
                    "\x1B[1mSTORAGE RETENTION:\x1B[0m {}",
                    response.storage_retention()
                )?;
                writeln!(&mut output)?;

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_build_information(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let builder = build_information("http://localhost:9090")?;

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let mut output = String::new();

                write!(&mut output, "\x1B[1mVERSION:\x1B[0m {}", response.version())?;
                writeln!(&mut output)?;

                write!(
                    &mut output,
                    "\x1B[1mREVISION:\x1B[0m {}",
                    response.revision()
                )?;
                writeln!(&mut output)?;

                write!(&mut output, "\x1B[1mBRANCH:\x1B[0m {}", response.branch())?;
                writeln!(&mut output)?;

                write!(
                    &mut output,
                    "\x1B[1mBUILD USER:\x1B[0m {}",
                    response.build_user()
                )?;
                writeln!(&mut output)?;

                write!(
                    &mut output,
                    "\x1B[1mBUILD DATE:\x1B[0m {}",
                    response.build_date()
                )?;
                writeln!(&mut output)?;

                write!(
                    &mut output,
                    "\x1B[1mGO VERSION:\x1B[0m {}",
                    response.go_version()
                )?;
                writeln!(&mut output)?;

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_tsdb_statistics(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let mut builder = tsdb_statistics("http://localhost:9090")?;

    if let Some(limit) = matches.get_one::<i64>("limit") {
        builder = builder.limit(*limit);
    }

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let mut output = String::new();

                write!(&mut output, "> \x1B[1mHEAD STATS\x1B[0m")?;
                writeln!(&mut output)?;

                let head_stats = response.head_stats();

                write!(
                    &mut output,
                    "    \x1B[1mNUM SERIES:\x1B[0m {}",
                    head_stats.num_series()
                )?;
                writeln!(&mut output)?;

                write!(
                    &mut output,
                    "    \x1B[1mCHUNK COUNT:\x1B[0m {}",
                    head_stats.chunk_count()
                )?;
                writeln!(&mut output)?;

                write!(
                    &mut output,
                    "    \x1B[1mMIN TIME:\x1B[0m {}",
                    head_stats.min_time()
                )?;
                writeln!(&mut output)?;

                write!(
                    &mut output,
                    "    \x1B[1mMAX TIME:\x1B[0m {}",
                    head_stats.max_time()
                )?;
                writeln!(&mut output)?;

                if !response.series_count_by_metric_name().is_empty() {
                    writeln!(&mut output)?;

                    write!(&mut output, "> \x1B[1mSERIES COUNT BY METRIC NAME\x1B[0m")?;
                    writeln!(&mut output)?;

                    for (idx, item) in response.series_count_by_metric_name().iter().enumerate() {
                        write!(&mut output, "    \x1B[3m#{}\x1B[0m", idx)?;
                        writeln!(&mut output)?;

                        write!(&mut output, "      \x1B[1mNAME:\x1B[0m {}", item.name())?;
                        writeln!(&mut output)?;

                        write!(&mut output, "      \x1B[1mVALUE:\x1B[0m {}", item.value())?;
                        writeln!(&mut output)?;
                    }
                }

                if !response.label_value_count_by_label_name().is_empty() {
                    writeln!(&mut output)?;

                    write!(
                        &mut output,
                        "> \x1B[1mLABEL VALUE COUNT BY LABEL NAME\x1B[0m"
                    )?;
                    writeln!(&mut output)?;

                    for (idx, item) in response
                        .label_value_count_by_label_name()
                        .iter()
                        .enumerate()
                    {
                        write!(&mut output, "    \x1B[3m#{}\x1B[0m", idx)?;
                        writeln!(&mut output)?;

                        write!(&mut output, "      \x1B[1mNAME:\x1B[0m {}", item.name())?;
                        writeln!(&mut output)?;

                        write!(&mut output, "      \x1B[1mVALUE:\x1B[0m {}", item.value())?;
                        writeln!(&mut output)?;
                    }
                }

                if !response.memory_in_bytes_by_label_name().is_empty() {
                    writeln!(&mut output)?;

                    write!(&mut output, "> \x1B[1mMEMORY IN BYTES BY LABEL NAME\x1B[0m")?;
                    writeln!(&mut output)?;

                    for (idx, item) in response.memory_in_bytes_by_label_name().iter().enumerate() {
                        write!(&mut output, "    \x1B[3m#{}\x1B[0m", idx)?;
                        writeln!(&mut output)?;

                        write!(&mut output, "      \x1B[1mNAME:\x1B[0m {}", item.name())?;
                        writeln!(&mut output)?;

                        write!(&mut output, "      \x1B[1mVALUE:\x1B[0m {}", item.value())?;
                        writeln!(&mut output)?;
                    }
                }

                if !response.series_count_by_label_value_pair().is_empty() {
                    writeln!(&mut output)?;

                    write!(
                        &mut output,
                        "> \x1B[1mSERIES COUNT BY LABEL VALUE PAIR\x1B[0m"
                    )?;
                    writeln!(&mut output)?;

                    for (idx, item) in response
                        .series_count_by_label_value_pair()
                        .iter()
                        .enumerate()
                    {
                        write!(&mut output, "    \x1B[3m#{}\x1B[0m", idx)?;
                        writeln!(&mut output)?;

                        write!(&mut output, "      \x1B[1mNAME:\x1B[0m {}", item.name())?;
                        writeln!(&mut output)?;

                        write!(&mut output, "      \x1B[1mVALUE:\x1B[0m {}", item.value())?;
                        writeln!(&mut output)?;
                    }
                }

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_wal_replay_statistics(matches: &ArgMatches) -> Result<(), anyhow::Error> {
    let builder = wal_replay_statistics("http://localhost:9090")?;

    if matches.get_flag("json") {
        let response = builder.get_raw().await?;
        println!("{}", response.text().await?);
    } else {
        match builder.get().await {
            Ok(response) => {
                let mut output = String::new();

                write!(&mut output, "\x1B[1mMIN:\x1B[0m {}", response.min())?;
                writeln!(&mut output)?;

                write!(&mut output, "\x1B[1mMAX:\x1B[0m {}", response.max())?;
                writeln!(&mut output)?;

                write!(&mut output, "\x1B[1mCURRENT:\x1B[0m {}", response.current())?;
                writeln!(&mut output)?;

                if let Some(state) = response.state() {
                    write!(&mut output, "\x1B[1mSTATE:\x1B[0m {:?}", state)?;
                    writeln!(&mut output)?;
                }

                print!("{}", output);
            }
            Err(error) => println!("{}", error),
        }
    }

    Ok(())
}

pub async fn get_health() -> Result<(), anyhow::Error> {
    if !is_server_healthy("http://localhost:9090").await? {
        anyhow::bail!("");
    }

    Ok(())
}

pub async fn get_readiness() -> Result<(), anyhow::Error> {
    if !is_server_ready("http://localhost:9090").await? {
        anyhow::bail!("");
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    // TODO: Figure out a way to unit-test the functions in this module.
}
