# Atlas-MARS

> Polyglot trading platform: Rust hot path, Go control plane, Python research.

Atlas-MARS is a research and engineering testbed for electronic-market
infrastructure. The hot path is Rust for predictable latency; the control
plane is Go; the research layer is Python.

## Repository layout

```
crates/      Rust workspace
services/    Standalone binaries
ai/          Python research layer
proto/       Protobuf contracts
docs/        Architecture overview + ADRs
deploy/      Docker compose, Prometheus, Grafana
```

## License

Licensed under either of MIT or Apache-2.0 at your option.
