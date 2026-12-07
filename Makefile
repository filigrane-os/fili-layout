PREFIX ?= /usr/local
CARGO ?= cargo

.PHONY: build test check install clean

build:
	$(CARGO) build --release --locked

test:
	$(CARGO) test --locked

# What CI runs
check: build test

install: build
	install -Dm755 target/release/fili-layout $(DESTDIR)$(PREFIX)/bin/fili-layout

clean:
	$(CARGO) clean
