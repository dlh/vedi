build:
	cargo build --release -p vedi

TARGET = $(or $(CARGO_TARGET_DIR),target)
WEB = $(TARGET)/vedi-web

# Writes vedi for a page to WEB, a module a site serves as it is. Without
# rustup, the target comes from the system: rust-wasm on Arch.
web:
	cargo build --profile web -p vedi-web --target wasm32-wasip1
	rm -rf "$(WEB)"
	mkdir -p "$(WEB)"
	cp "$(TARGET)/wasm32-wasip1/web/vedi_web.wasm" $(addprefix vedi-web/web/,pager.js vedi.js vedi.css package.json) vedi-web/README.md LICENSE "$(WEB)/"

# Runs what web wrote; needs node.
web-test: web
	node vedi-web/web/test.mjs "$(WEB)" site/src/log.txt

# Compares the page's pixels with vedi's cells; needs node and firefox.
web-check: web
	node vedi-web/web/check.mjs "$(WEB)"

# Sends the page touches and says whose each swipe was; needs node and firefox.
web-touch: web
	node vedi-web/web/touch.mjs "$(WEB)"

install:
	cargo install --path vedi --locked

test: fmt-check lint-keys
	cargo clippy --workspace --all-targets -- -D warnings
	cargo test --workspace

# Writes target/LICENSE-THIRD-PARTY; fails on a dependency license
# .config/about.toml does not accept. Needs cargo-about (mise install).
licenses:
	mkdir -p target
	cargo about generate --locked --fail -c .config/about.toml -m vedi/Cargo.toml -o target/LICENSE-THIRD-PARTY .config/about.hbs

bench:
	cargo bench -p vedi

BENCH_GIT_BRANCH ?= main
BENCH_COUNT ?= 20
BENCH_ROUNDS ?= 3
BENCH_FILTER ?=
BENCH_JOBS ?= 1

# BENCH_FILTER, a regex, picks benchmarks. Its value is taken as given:
# expanded, make would read a $ in it as a variable of its own.
bench-compare:
	JOBS=$(BENCH_JOBS) bin/bench-compare $(BENCH_GIT_BRANCH) $(BENCH_COUNT) $(BENCH_ROUNDS) '$(value BENCH_FILTER)'

MINUS_PAGER := bench-pagers/minus-pager

# Needs less on PATH; takes a few minutes. BENCHFLAGS: --lines, --runs.
bench-pagers: build
	cargo build --release -q --locked --manifest-path $(MINUS_PAGER)/Cargo.toml
	cargo run --release -q -p bench-pagers -- --vedi $(CURDIR)/target/release/vedi --minus $(CURDIR)/$(MINUS_PAGER)/target/release/minus-pager $(BENCHFLAGS)

# Needs vhs and bat (mise install), and ttyd and ffmpeg (brew install). A video
# is recorded when its tape or input is newer; -B forces it. The config home
# holds no vedi.conf, so the demos run with the defaults.
MEDIA_ENV = PATH="$(CURDIR)/target/release:$$PATH" XDG_CONFIG_HOME="$(CURDIR)/docs/media"
VIDEOS = $(patsubst %.tape,%.mp4,$(wildcard docs/media/*.tape))

media: media-videos media-themes

media-videos: $(VIDEOS)

docs/media/demo.mp4 docs/media/menu.mp4: docs/media/sample.txt
docs/media/menu.mp4: docs/media/sample-table.txt
docs/media/filter.mp4: vedi/src/app/status.rs
docs/media/pin.mp4: docs/media/sample-table.txt
$(VIDEOS): docs/media/terminal/vedi.tape vedi/src/input/builtin/themes/vedi.conf

# ffmpeg encodes it again: vhs's own mp4 is half again the size, and its
# index is at the end, where a browser must fetch it before the first frame.
docs/media/%.mp4: docs/media/%.tape | build
	$(MEDIA_ENV) vhs $<
	ffmpeg -v error -y -i $@ -an -c:v libx264 -preset veryslow -tune animation -crf 28 -pix_fmt yuv420p -movflags +faststart $(@:.mp4=.small.mp4)
	mv $(@:.mp4=.small.mp4) $@

media-themes: build
	$(MEDIA_ENV) bin/theme-previews

media-social: build
	$(MEDIA_ENV) bin/social-preview

# Builds the website into site/dist; needs node.
# The home page runs vedi itself, which web wrote.
site: web
	web="$$(cd "$(WEB)" && pwd)" && cd site && npm ci --no-audit --no-fund && VEDI_WEB="$$web" node build.mjs

SITE_PORT ?= 8000

site-serve: site
	python3 -m http.server $(SITE_PORT) --bind 127.0.0.1 --directory site/dist

fmt:
	cargo fmt --all

# Shows what rustfmt would change and fails; never rewrites.
fmt-check:
	cargo fmt --all --check

# Fails on a key outside backticks in README.md or docs/.
lint-keys:
	@bin/lint-keys

COMMITS ?= origin/main..HEAD

# Checks the messages of COMMITS against docs/development.md's Commits section.
lint-commit:
	@bin/lint-commit -r $(COMMITS)

# Fails when Cargo.lock is out of date; never rewrites.
tidy:
	cargo metadata --locked --format-version 1 >/dev/null

# Needs cargo-audit (mise install).
audit:
	cargo audit

outdated:
	cargo update --dry-run --verbose

# Needs goreleaser (mise install) and a git remote.
release-check:
	goreleaser check

# Prints the next tag, from the commits since the last one.
next-version:
	@bin/next-version

# Prepends the next release's entry to CHANGELOG.md, to edit before
# release-tag, which otherwise writes it.
changelog:
	@bin/changelog -w

# Prints the notes the next release carries: the first CHANGELOG.md entry.
release-notes:
	@bin/release-notes

# Writes the AUR packages to dist/aur/, for makepkg on Arch; needs goreleaser
# and gh.
aur:
	@bin/aur-package

# Writes and commits the CHANGELOG.md entry unless it is there, then tags
# HEAD with the next version; pushing the tag releases it.
release-tag: audit
	@bin/release-tag

clean:
	cargo clean

.PHONY: \
	audit \
	aur \
	bench \
	bench-compare \
	bench-pagers \
	build \
	changelog \
	clean \
	fmt \
	fmt-check \
	install \
	licenses \
	lint-commit \
	lint-keys \
	media \
	media-social \
	media-themes \
	media-videos \
	next-version \
	outdated \
	release-check \
	release-notes \
	release-tag \
	site \
	site-serve \
	test \
	tidy \
	web \
	web-check \
	web-test \
	web-touch
