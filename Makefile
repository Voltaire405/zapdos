.PHONY: dev

# Dev mode with hot reload
dev:
	cd app && ui/node_modules/.bin/tauri dev
