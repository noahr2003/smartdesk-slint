.PHONY: pi

pi: 
	cargo build --release --config .cargo/pi-config.toml
