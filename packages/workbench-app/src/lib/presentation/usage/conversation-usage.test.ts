import assert from "node:assert/strict";
import { test } from "node:test";
import {
  cacheWarmNote,
  conversationUsageMetrics,
  expectedCacheRate,
  isCacheRateCritical,
  summarizeConversationUsage,
} from "./conversation-usage.js";

function metrics(responseCount: number, cachedPercent: number) {
  return conversationUsageMetrics({
    responseCount,
    input: 100 - cachedPercent,
    output: 0,
    cacheRead: cachedPercent,
    cacheWrite: 0,
    totalTokens: 100,
    cost: 0,
    cacheWarmCount: 0,
    cacheWarmCost: 0,
  });
}

void test("expected all-time cache rate rises with the response count", () => {
  assert.equal(expectedCacheRate(10), null);
  assert.equal(expectedCacheRate(11), 50);
  assert.equal(expectedCacheRate(21), 70);
  assert.equal(expectedCacheRate(31), 80);
  assert.equal(expectedCacheRate(51), 85);
  assert.equal(expectedCacheRate(500), 85);
});

void test("warns only once enough responses exist and below the tier", () => {
  assert.equal(isCacheRateCritical(metrics(10, 5)), false);
  assert.equal(isCacheRateCritical(metrics(11, 49)), true);
  assert.equal(isCacheRateCritical(metrics(11, 50)), false);
  assert.equal(isCacheRateCritical(metrics(25, 65)), true);
  assert.equal(isCacheRateCritical(metrics(60, 84)), true);
  assert.equal(isCacheRateCritical(metrics(60, 95)), false);
});

void test("cache refreshes add cost but not tokens or responses", () => {
  const usage = {
    input: 1,
    output: 1,
    cacheRead: 10,
    cacheWrite: 0,
    totalTokens: 12,
    cost: 0.5,
  };
  const summary = summarizeConversationUsage(
    [{ usage }, {}],
    [{ ...usage, output: 0, totalTokens: 11, cost: 0.25 }],
  );
  assert.equal(summary.responseCount, 1);
  assert.equal(summary.cacheWarmCount, 1);
  assert.equal(summary.cacheWarmCost, 0.25);
  assert.equal(summary.cacheRead, 10);
  assert.equal(summary.cost, 0.75);
});

void test("the cache refresh note appears only with refreshes", () => {
  assert.equal(
    cacheWarmNote({ cacheWarmCount: 0, cacheWarmCost: 0 }),
    undefined,
  );
  assert.equal(
    cacheWarmNote({ cacheWarmCount: 3, cacheWarmCost: 0.123 }),
    "Includes $0.12 for 3 prompt cache refreshes",
  );
  assert.equal(
    cacheWarmNote({ cacheWarmCount: 1, cacheWarmCost: 0.001 }),
    "Includes <$0.01 for 1 prompt cache refresh",
  );
  assert.equal(
    cacheWarmNote({ cacheWarmCount: 2, cacheWarmCost: 0 }),
    "Includes 2 prompt cache refreshes",
  );
});
