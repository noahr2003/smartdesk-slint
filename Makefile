.PHONY: pi

pi: 
	cargo build --release --config .cargo/pi-config.toml
	scp target/aarch64-unknown-linux-gnu/release/smartdesk pi:/home/