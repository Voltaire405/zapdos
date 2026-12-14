.PHONY: dev install

dev:
	cd app && ZAPDOS_KEY_ACCOUNT=anthropic-dev ui/node_modules/.bin/tauri dev --config '{"identifier":"com.voltaire405.zapdos.dev","productName":"Zapdos Dev"}'

install:
	mkdir -p target
	/usr/bin/lockf -k target/install.lock bash scripts/install-macos.sh

.PHONY: release release-check

export VERSION REPO
release release-check:
	mkdir -p target
	/usr/bin/lockf -k target/install.lock node scripts/release.mjs $@
