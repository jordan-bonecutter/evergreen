.DEFAULT_GOAL := help

NODE ?= node
PYTHON ?= python3
AWS_REGION ?= us-east-2
WEBSITE_DOMAIN ?= evergreenlang.net
WEBSITE_STACK_NAME ?= EvergreenWebsite
PORT ?= 4173

needs = $(if $($(1)),,$(error set $(1) in the environment))

.PHONY: help verify website website-test website-serve login publish

help:
	@echo "make verify         Build the compiler to its fixed point and run every test"
	@echo "make website        Build the website and Wasm compiler"
	@echo "make website-test   Build and test the browser compiler"
	@echo "make website-serve  Build and serve locally on port $(PORT)"
	@echo "make login          Renew the AWS SSO session of AWS_PROFILE"
	@echo "make publish        Build, test, and publish to $(WEBSITE_DOMAIN) (needs WEBSITE_HOSTED_ZONE_ID)"

verify:
	./verify.sh

website:
	"$(NODE)" web/build.mjs

website-test: website
	"$(NODE)" --test web/tests/compiler.test.mjs

website-serve: website
	"$(PYTHON)" -m http.server "$(PORT)" --directory web/dist --bind 127.0.0.1

login:
	$(call needs,AWS_PROFILE)
	aws sso login --profile "$(AWS_PROFILE)"

publish:
	$(call needs,WEBSITE_HOSTED_ZONE_ID)
	"$(NODE)" web/deploy-aws.mjs \
		--region "$(AWS_REGION)" \
		--stack-name "$(WEBSITE_STACK_NAME)" --domain "$(WEBSITE_DOMAIN)" \
		--hosted-zone-id "$(WEBSITE_HOSTED_ZONE_ID)"
