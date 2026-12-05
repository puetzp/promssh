# promssh

This is a personal project aimed at discovering how OpenSSH can be leveraged as a secure network transport and authentication tool when building CLI tools.

The `promssh` binary lets you query a remote Prometheus server instance via SSH. On each invocation `promssh` sends requests the local HTTP API endpoint of the Prometheus server, which is hardcoded to `localhost:9090`.

Depending on the use case, `promssh` either prints the raw JSON response or a "human-readable" form of the response data. Thus the application can be used in scripts or directly on the command line.

## Why?

Because it is a cheap way of querying the Prometheus HTTP API without having to worry about exposing unauthenticated endpoints or enabling TLS. When SSH is used as a transport the Prometheus endpoint is not required to listen on any IP addresses other than `127.0.0.1`.

CLI tools also offer the benefit of integrating well with existing tools. For example using both `watch` and `promssh` enables a cheap alerting dashboard in the terminal:

```sh
$ watch -n 30 ssh  promssh@monitoring.test.internal alerts
Every 30.0s: ssh promssh@monitoring.test.internal alerts

 > #0:
   PENDING since 2026-12-05 17:46:06 => VALUE: 1
   LABELS
     alertname: FailedSystemdUnit
     instance: monitoring.test.internal:9100
     job: node
     name: chrony.service
     severity: critical
     state: failed
     type: forking
   ANNOTATIONS
     summary: Systemd unit chrony.service has failed
```

Though it is likely that this way of interacting with Prometheus may not scale well.

## How it works

The OpenSSH server is configured via `ForceCommand` to execute `promssh` whenever a user by the same name starts a new session. The CLI arguments are forwarded to the application and `promssh` parses them similar to a shell (respecting quotes etc.).

The CLI arguments are named similar to the HTTP query parameters from the [Prometheus documentation](https://prometheus.io/docs/prometheus/latest/querying/api/). Parameters are mostly passed to the HTTP API without extended validation. When paramters are invalid Prometheus returns an error message, which is either printed as plain JSON or in human-readable form.

Each subcommand implements a `--json` option to that end.

### CLI invocations

On the client side the OpenSSH client `ssh` is used to interact with `promssh` on the server side. Since `promssh` is a CLI tool, CLI arguments and options are passed to `ssh` which in turn passes them on to the `promssh` process once its started. For example:

```sh
# Show usage.
$ ssh promssh@monitoring.test.internal help

# List active and dropped targets in human-readable form.
$ ssh promssh@monitoring.test.internal targets

# Do the same but return the raw JSON data.
$ ssh promssh@monitoring.test.internal targets --json

# Execute an instant query.
$ ssh promssh@monitoring.test.internal instant-query '{job=\"node\"}'

# Pass the query from stdin instead to work around the intricacies of quoting
# when both a shell and SSH are involved.
$ echo '{job="node"}' | ssh promssh@monitoring.test.internal instant-query

# Display recording rules.
$ ssh promssh@monitoring.test.internal rules --type=record

# Return time series that match certain label selectors.
$ ssh promssh@monitoring.test.internal series --match '{instance=~\"ntp.*?\"}' --json
```

## Building

Once a Rust toolchain is installed via `cargo`, the application and the DEB package can be built with:

```sh
$ cargo install cargo-deb
$ cargo deb -p promssh
```

## Installation

The application is designed to run on systemd-enabled Debian servers only.

1. Install the DEB package on the server:

```sh
$ dpkg -i <path-to-deb>
```

2. Inspect the `sshd` configuration snippet in `/etc/ssh/sshd_config.d/promssh.conf` and tailor it to your needs.
