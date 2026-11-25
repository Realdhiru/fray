PREFIX ?= /usr/local
BINDIR ?= $(PREFIX)/bin
CARGO ?= cargo

.PHONY: all build release test clean install uninstall check lint

all: release

build:
	$(CARGO) build --workspace

release:
	$(CARGO) build --release --workspace

check:
	$(CARGO) check --workspace

test:
	$(CARGO) test --workspace

lint:
	$(CARGO) clippy --workspace --all-targets -- -D warnings

install: release
	install -d $(DESTDIR)$(BINDIR)
	install -m 755 target/release/fray $(DESTDIR)$(BINDIR)/fray

uninstall:
	rm -f $(DESTDIR)$(BINDIR)/fray

clean:
	$(CARGO) clean
