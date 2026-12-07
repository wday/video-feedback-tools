# Plugin build and deploy system
# Reads plugins.json for the plugin registry.
#
# Usage:
#   make build                          - build all plugins
#   make deploy                         - deploy all plugins to Resolume
#   make release                        - build + deploy all
#   make build PLUGIN=voronoi_reactive  - build one plugin
#   make deploy PLUGIN=voronoi_reactive - deploy one plugin
#   make audit                          - run security & quality promotion gate
#   make preview                        - start browser preview server
#   make list                           - list registered plugins

REGISTRY      := plugins.json

ifeq ($(shell uname -s),Darwin)
MACOS         := 1
TARGET_DIR    := build/macos
RESOLUME_DIR  ?= $(HOME)/Documents/Resolume Avenue/Extra Effects
export RESOLUME_DIR
else
# Windows account name, detected via cmd.exe; override with `make WIN_USER=...`.
WIN_USER      ?= $(shell cmd.exe /c "echo %USERNAME%" 2>/dev/null | tr -d '\r')
export WIN_USER
TARGET_DIR    := /mnt/c/Users/$(WIN_USER)/.cargo-target/ffgl-rs/release
RESOLUME_DIR  ?= /mnt/c/Users/$(WIN_USER)/Documents/Resolume Avenue/Extra Effects
endif

PLUGINS_ALL   := $(shell python3 -c 'import json, sys; [print(p["name"]) for p in json.load(open(sys.argv[1], encoding="utf-8"))["plugins"]]' "$(REGISTRY)" 2>/dev/null)

.PHONY: build deploy release preview clean list audit

list:
	@python3 -c 'import json, sys; plugins = json.load(open(sys.argv[1], encoding="utf-8"))["plugins"]; print("Registered plugins:"); [print("  %-20s type=%-5s dll=%s" % (p["name"], p["type"], p["dll"])) for p in plugins]' "$(REGISTRY)"

build:
ifdef PLUGIN
	./scripts/build-plugin.sh "$(PLUGIN)"
else
	@set -e; for p in $(PLUGINS_ALL); do ./scripts/build-plugin.sh "$$p"; done
endif

deploy:
ifdef PLUGIN
	@$(MAKE) --no-print-directory _deploy_one NAME="$(PLUGIN)"
else
	@set -e; for p in $(PLUGINS_ALL); do $(MAKE) --no-print-directory _deploy_one NAME="$$p"; done
endif

release: build deploy

ifdef MACOS
_deploy_one:
	@./scripts/deploy-mac.sh "$(NAME)"
else
_deploy_one:
	@set -euo pipefail; \
	PDLL="$$(python3 -c 'import json, sys; reg, name = sys.argv[1], sys.argv[2]; matches = [p["dll"] for p in json.load(open(reg, encoding="utf-8"))["plugins"] if p["name"] == name]; sys.exit(f"Unknown plugin: {name}") if not matches else print(matches[0])' "$(REGISTRY)" "$(NAME)")"; \
	case "$$PDLL" in \
		*[!a-zA-Z0-9_.-]*|""|*..* ) echo "==> ERROR: unsafe dll name '$$PDLL'" >&2; exit 1 ;; \
	esac; \
	mkdir -p "$(RESOLUME_DIR)"; \
	if [ ! -f "$(TARGET_DIR)/$$PDLL" ]; then \
		echo "==> ERROR: $(TARGET_DIR)/$$PDLL not found. Run 'make build PLUGIN=$(NAME)' first." >&2; \
		exit 1; \
	elif cp "$(TARGET_DIR)/$$PDLL" "$(RESOLUME_DIR)/$$PDLL"; then \
		echo "==> Deployed $$PDLL to $(RESOLUME_DIR)/"; \
	else \
		echo "==> ERROR: could not copy $$PDLL — is Resolume holding the DLL? Close it and re-run." >&2; \
		exit 1; \
	fi
endif

preview:
	./scripts/preview.sh

audit:
	./scripts/audit.sh

clean:
ifdef MACOS
	rm -rf "$(TARGET_DIR)"
else
	rm -f "$(TARGET_DIR)"/*.dll
endif
