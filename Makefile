.PHONY: build install test licenses audit outdated bench bench-compare bench-pagers media media-gifs media-themes media-social site site-serve site-posters fmt fmt-check tidy lint-commit release-check next-version changelog release-notes release-tag aur clean

build:
	cargo build --release -p vedi

install:
	cargo install --path vedi --locked

test: fmt-check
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

# Needs less on PATH; takes a few minutes. BENCHFLAGS: --lines, --runs.
bench-pagers: build
	cargo run --release -q -p bench-pagers -- --vedi $(CURDIR)/target/release/vedi $(BENCHFLAGS)

# Needs vhs and bat (mise install), and ttyd and ffmpeg (brew install). A gif is
# recorded when its tape or input is newer; -B forces it. The config home holds
# no vedi.conf, so the demos run with the defaults.
MEDIA_ENV = PATH="$(CURDIR)/target/release:$$PATH" XDG_CONFIG_HOME="$(CURDIR)/docs/media"
GIFS = $(patsubst %.tape,%.gif,$(wildcard docs/media/*.tape))

media: media-gifs media-themes

media-gifs: $(GIFS)

docs/media/demo.gif docs/media/menu.gif: docs/media/sample.txt
docs/media/filter.gif: vedi/src/app/status.rs
docs/media/pin.gif: docs/media/sample-table.txt
$(GIFS): docs/media/terminal/dracula.tape vedi/src/input/builtin/themes/dracula.conf

docs/media/%.gif: docs/media/%.tape | build
	$(MEDIA_ENV) vhs $<

media-themes: build
	$(MEDIA_ENV) bin/theme-previews

media-social: build
	$(MEDIA_ENV) bin/social-preview

# Builds the website into site/dist; needs node.
site:
	cd site && npm ci --no-audit --no-fund && node build.mjs

SITE_PORT ?= 8000

site-serve: site
	python3 -m http.server $(SITE_PORT) --bind 127.0.0.1 --directory site/dist

# The stills the website shows until a recording is played; needs ffmpeg.
site-posters:
	ffmpeg -v error -y -ss 8 -i docs/media/demo.gif -frames:v 1 site/src/img/demo.png
	ffmpeg -v error -y -ss 4.6 -i docs/media/filter.gif -frames:v 1 site/src/img/filter.png
	ffmpeg -v error -y -ss 3.6 -i docs/media/menu.gif -frames:v 1 site/src/img/menu.png
	ffmpeg -v error -y -ss 17.8 -i docs/media/pin.gif -frames:v 1 site/src/img/pin.png

fmt:
	cargo fmt --all

# Shows what rustfmt would change and fails; never rewrites.
fmt-check:
	cargo fmt --all --check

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
