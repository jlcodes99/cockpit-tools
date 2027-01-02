import assert from "node:assert/strict";
import test from "node:test";

import { findClaudeApiProviderPresetById, inferClaudeApiKeyField } from "./claudeProviderPresets.ts";
import { findClaudeDesktopGatewayProviderPresetById } from "./claudeDesktopProviderPresets.ts";

test("AIGROW Claude Code preset maps every role to an AIGROW model", () => {
  const preset = findClaudeApiProviderPresetById("aigrow");
  assert.ok(preset);
  assert.deepEqual(preset.baseUrls, ["https://aigrow.gg"]);
  assert.equal(inferClaudeApiKeyField(preset), "ANTHROPIC_AUTH_TOKEN");
  assert.equal(preset.extraEnv?.ANTHROPIC_MODEL, "claude-haiku-5.5");
  assert.equal(preset.extraEnv?.ANTHROPIC_DEFAULT_SONNET_MODEL, "claude-sonnet-5.5");
  assert.equal(preset.extraEnv?.ANTHROPIC_DEFAULT_OPUS_MODEL, "claude-opus-5.5");
  assert.deepEqual(preset.modelCatalog, [
    "claude-haiku-5.5",
    "claude-sonnet-5.6",
    "claude-sonnet-5.5",
    "claude-opus-5.6",
    "claude-opus-5.5",
  ]);
});

test("AIGROW Claude Desktop preset maps the desktop roles locally", () => {
  const preset = findClaudeDesktopGatewayProviderPresetById("aigrow");
  assert.ok(preset);
  assert.equal(preset.authScheme, "bearer");
  assert.equal(preset.connectionMode, "local_mapping");
  assert.deepEqual(
    preset.modelMappings.map((mapping) => mapping.upstreamModel),
    ["claude-sonnet-5.5", "claude-opus-5.5", "claude-haiku-5.5"],
  );
});

test("LLMTR Claude Code preset maps every role to an LLMTR model", () => {
  const preset = findClaudeApiProviderPresetById("llmtr");
  assert.ok(preset);
  assert.deepEqual(preset.baseUrls, ["https://llmtr.com"]);
  assert.equal(inferClaudeApiKeyField(preset), "ANTHROPIC_AUTH_TOKEN");
  assert.equal(preset.extraEnv?.ANTHROPIC_MODEL, "anthropic/claude-sonnet-5.5");
  assert.deepEqual(preset.modelCatalog, [
    "anthropic/claude-sonnet-5.5",
    "anthropic/claude-haiku-5.5",
    "anthropic/claude-opus-5.5",
  ]);
});

test("LLMTR Claude Desktop preset maps the desktop roles locally", () => {
  const preset = findClaudeDesktopGatewayProviderPresetById("llmtr");
  assert.ok(preset);
  assert.equal(preset.authScheme, "bearer");
  assert.equal(preset.connectionMode, "local_mapping");
  assert.deepEqual(
    preset.modelMappings.map((mapping) => mapping.upstreamModel),
    ["anthropic/claude-sonnet-5.5", "anthropic/claude-opus-5.5", "anthropic/claude-haiku-5.5"],
  );
  assert.ok(preset.modelMappings.every((mapping) => mapping.supports1m === true));
});

test("Morse Claude Code preset maps every role to a Morse model", () => {
  const preset = findClaudeApiProviderPresetById("morse");
  assert.ok(preset);
  assert.deepEqual(preset.baseUrls, ["https://inference.trymorse.ai"]);
  assert.equal(inferClaudeApiKeyField(preset), "ANTHROPIC_AUTH_TOKEN");
  assert.equal(preset.extraEnv?.ANTHROPIC_MODEL, "deepseek/deepseek-v4.1-flash");
  assert.equal(preset.extraEnv?.ANTHROPIC_DEFAULT_OPUS_MODEL, "deepseek/deepseek-v4-pro-0813");
  assert.deepEqual(preset.modelCatalog, [
    "deepseek/deepseek-v4.1-flash",
    "z-ai/glm-5.3-uncensored",
    "deepseek/deepseek-v4-pro-0813",
    "z-ai/glm-5.3",
  ]);
});

test("Morse Claude Desktop preset maps the desktop roles locally", () => {
  const preset = findClaudeDesktopGatewayProviderPresetById("morse");
  assert.ok(preset);
  assert.equal(preset.authScheme, "bearer");
  assert.equal(preset.connectionMode, "local_mapping");
  assert.deepEqual(
    preset.modelMappings.map((mapping) => mapping.upstreamModel),
    ["deepseek/deepseek-v4.1-flash", "deepseek/deepseek-v4-pro-0813", "deepseek/deepseek-v4.1-flash"],
  );
  assert.ok(preset.modelMappings.every((mapping) => mapping.supports1m === true));
});

test("Impact Relay Claude Code preset maps every role to an Impact Relay model", () => {
  const preset = findClaudeApiProviderPresetById("impact-relay");
  assert.ok(preset);
  assert.deepEqual(preset.baseUrls, ["https://api.impact-relay.com"]);
  assert.equal(inferClaudeApiKeyField(preset), "ANTHROPIC_AUTH_TOKEN");
  assert.equal(preset.extraEnv?.ANTHROPIC_MODEL, "claude-sonnet-5-5");
  assert.deepEqual(preset.modelCatalog, ["claude-sonnet-5-5", "claude-haiku-5-5", "claude-opus-5-5"]);
});

test("Impact Relay Claude Desktop preset maps the desktop roles locally", () => {
  const preset = findClaudeDesktopGatewayProviderPresetById("impact-relay");
  assert.ok(preset);
  assert.equal(preset.authScheme, "bearer");
  assert.equal(preset.connectionMode, "local_mapping");
  assert.deepEqual(
    preset.modelMappings.map((mapping) => mapping.upstreamModel),
    ["claude-sonnet-5-5", "claude-opus-5-5", "claude-haiku-5-5"],
  );
  assert.ok(preset.modelMappings.every((mapping) => mapping.supports1m === true));
});

test("Anubis Router Claude Code preset uses bearer auth and its default models", () => {
  const preset = findClaudeApiProviderPresetById("anubis-router");
  assert.ok(preset);
  assert.deepEqual(preset.baseUrls, ["https://api.anubisrouter.com"]);
  assert.equal(inferClaudeApiKeyField(preset), "ANTHROPIC_AUTH_TOKEN");
  assert.equal(preset.extraEnv?.ANTHROPIC_MODEL, "anthropic/claude-sonnet-5.5");
  assert.equal(preset.extraEnv?.ANTHROPIC_DEFAULT_OPUS_MODEL, "anthropic/claude-opus-5.5");
  assert.deepEqual(preset.modelCatalog, [
    "anthropic/claude-sonnet-5.5",
    "anthropic/claude-haiku-5.5",
    "anthropic/claude-opus-5.5",
  ]);
});

test("Anubis Router Claude Desktop preset maps local roles", () => {
  const preset = findClaudeDesktopGatewayProviderPresetById("anubis-router");
  assert.ok(preset);
  assert.deepEqual(preset.baseUrls, ["https://api.anubisrouter.com"]);
  assert.equal(preset.authScheme, "bearer");
  assert.equal(preset.connectionMode, "local_mapping");
  assert.deepEqual(
    preset.modelMappings.map((mapping) => mapping.upstreamModel),
    ["anthropic/claude-sonnet-5.5", "anthropic/claude-opus-5.5", "anthropic/claude-haiku-5.5"],
  );
  assert.ok(preset.modelMappings.every((mapping) => mapping.supports1m !== true));
});

test("TopxAI Claude Code preset maps every role to a TopxAI model", () => {
  const preset = findClaudeApiProviderPresetById("topxai");
  assert.ok(preset);
  assert.deepEqual(preset.baseUrls, ["https://api.topxai.xyz"]);
  assert.equal(inferClaudeApiKeyField(preset), "ANTHROPIC_AUTH_TOKEN");
  assert.equal(preset.extraEnv?.ANTHROPIC_MODEL, "topx-arc");
  assert.deepEqual(preset.modelCatalog, ["topx-arc", "topx-pip", "topx-orb"]);
});

test("TopxAI Claude Desktop preset maps the desktop roles locally", () => {
  const preset = findClaudeDesktopGatewayProviderPresetById("topxai");
  assert.ok(preset);
  assert.equal(preset.authScheme, "bearer");
  assert.equal(preset.connectionMode, "local_mapping");
  assert.deepEqual(
    preset.modelMappings.map((mapping) => mapping.upstreamModel),
    ["topx-arc", "topx-orb", "topx-pip"],
  );
  assert.ok(preset.modelMappings.every((mapping) => mapping.supports1m === true));
});

test("RuAPI Claude Code preset maps every role to a RuAPI model", () => {
  const preset = findClaudeApiProviderPresetById("ruapi");
  assert.ok(preset);
  assert.deepEqual(preset.baseUrls, ["https://www.ruapi.ai"]);
  assert.equal(inferClaudeApiKeyField(preset), "ANTHROPIC_AUTH_TOKEN");
  assert.equal(preset.extraEnv?.ANTHROPIC_MODEL, "claude-sonnet-5-5");
  assert.deepEqual(preset.modelCatalog, ["claude-sonnet-5-5", "claude-haiku-5-5", "claude-opus-5-5"]);
});

test("RuAPI Claude Desktop preset maps the desktop roles locally", () => {
  const preset = findClaudeDesktopGatewayProviderPresetById("ruapi");
  assert.ok(preset);
  assert.equal(preset.authScheme, "bearer");
  assert.equal(preset.connectionMode, "local_mapping");
  assert.deepEqual(
    preset.modelMappings.map((mapping) => mapping.upstreamModel),
    ["claude-sonnet-5-5", "claude-opus-5-5", "claude-haiku-5-5"],
  );
  assert.ok(preset.modelMappings.every((mapping) => !mapping.supports1m));
});

test("Infer Claude Code preset maps every role to an Infer model", () => {
  const preset = findClaudeApiProviderPresetById("infer");
  assert.ok(preset);
  assert.deepEqual(preset.baseUrls, ["https://infer.flow7.org"]);
  assert.equal(inferClaudeApiKeyField(preset), "ANTHROPIC_AUTH_TOKEN");
  assert.equal(preset.extraEnv?.ANTHROPIC_MODEL, "infer/claude-sonnet-5-5:low-cost");
  assert.equal(preset.extraEnv?.ANTHROPIC_DEFAULT_HAIKU_MODEL, "infer/claude-sonnet-5-5:low-cost");
  assert.equal(preset.extraEnv?.ANTHROPIC_DEFAULT_OPUS_MODEL, "infer/claude-opus-5-5:low-cost");
  assert.equal(preset.extraEnv?.CLAUDE_CODE_DISABLE_EXPERIMENTAL_BETAS, "1");
  assert.deepEqual(preset.modelCatalog, ["infer/claude-sonnet-5-5:low-cost", "infer/claude-opus-5-5:low-cost"]);
});

test("Infer Claude Desktop preset maps the desktop roles locally", () => {
  const preset = findClaudeDesktopGatewayProviderPresetById("infer");
  assert.ok(preset);
  assert.equal(preset.authScheme, "bearer");
  assert.equal(preset.connectionMode, "local_mapping");
  assert.deepEqual(
    preset.modelMappings.map((mapping) => mapping.upstreamModel),
    ["infer/claude-sonnet-5-5:low-cost", "infer/claude-opus-5-5:low-cost", "infer/claude-sonnet-5-5:low-cost"],
  );
});

test("Brocoding Claude Code preset maps every role to a Brocoding model", () => {
  const preset = findClaudeApiProviderPresetById("brocoding");
  assert.ok(preset);
  assert.deepEqual(preset.baseUrls, ["https://brocod.ing"]);
  assert.equal(inferClaudeApiKeyField(preset), "ANTHROPIC_AUTH_TOKEN");
  assert.equal(preset.extraEnv?.ANTHROPIC_MODEL, "claude-sonnet-5.5");
  assert.deepEqual(preset.modelCatalog, ["claude-sonnet-5.5", "claude-haiku-5.5", "claude-opus-5.5"]);
});

test("Brocoding Claude Desktop preset maps the desktop roles locally", () => {
  const preset = findClaudeDesktopGatewayProviderPresetById("brocoding");
  assert.ok(preset);
  assert.equal(preset.authScheme, "bearer");
  assert.equal(preset.connectionMode, "local_mapping");
  assert.deepEqual(
    preset.modelMappings.map((mapping) => mapping.upstreamModel),
    ["claude-sonnet-5.5", "claude-opus-5.5", "claude-haiku-5.5"],
  );
});

test("both MiniMax Claude Code catalogs offer M4", () => {
  for (const presetId of ["minimax", "minimax_global"]) {
    const preset = findClaudeApiProviderPresetById(presetId);
    assert.ok(preset?.modelCatalog?.includes("MiniMax-M4"));
  }
});
