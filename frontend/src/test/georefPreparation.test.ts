declare const process: {
  env: Record<string, string | undefined>;
  execPath: string;
};

// The frontend deliberately has no @types/node dependency; these tests invoke the built-in Node helper only.
// @ts-expect-error Node runtime import; intentionally not a frontend dependency.
import { execFileSync } from "node:child_process";
// @ts-expect-error Node runtime import; intentionally not a frontend dependency.
import { createHash } from "node:crypto";
// @ts-expect-error Node runtime import; intentionally not a frontend dependency.
import * as fs from "node:fs";
// @ts-expect-error Node runtime import; intentionally not a frontend dependency.
import os from "node:os";
// @ts-expect-error Node runtime import; intentionally not a frontend dependency.
import path from "node:path";
// @ts-expect-error Node runtime import; intentionally not a frontend dependency.
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const repositoryRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const scriptPath = path.join(repositoryRoot, "frontend/scripts/prepare-georef.mjs");
const sourcePath = path.join(repositoryRoot, "backend/data/georef");

function sha256(bytes: Uint8Array) {
  return createHash("sha256").update(bytes).digest("hex");
}

function runPreparation(sourceDirectory: string, outputDirectory: string) {
  return execFileSync(process.execPath, [scriptPath], {
    env: { ...process.env, GEOREF_SOURCE_DIR: sourceDirectory, GEOREF_OUTPUT_DIR: outputDirectory },
    encoding: "utf8",
  });
}

function updateNormalizedChecksum(
  sourceDirectory: string,
  fileName: "provinces.json" | "localities.json",
) {
  const manifestPath = path.join(sourceDirectory, "manifest.json");
  const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8")) as {
    normalized_sha256: { provinces_json: string; localities_json: string };
  };
  manifest.normalized_sha256[fileName === "provinces.json" ? "provinces_json" : "localities_json"] =
    sha256(fs.readFileSync(path.join(sourceDirectory, fileName)));
  fs.writeFileSync(manifestPath, JSON.stringify(manifest));
}

function expectPreparationFailure(
  sourceDirectory: string,
  outputDirectory: string,
  reason: string,
) {
  let failure: { status?: number; stderr?: unknown } | undefined;
  try {
    runPreparation(sourceDirectory, outputDirectory);
  } catch (error) {
    failure = error as { status?: number; stderr?: unknown };
  }
  expect(failure?.status).not.toBe(0);
  expect(String(failure?.stderr)).toContain(reason);
  expect(fs.existsSync(outputDirectory)).toBe(false);
}

function withFixture(callback: (sourceDirectory: string, outputDirectory: string) => void) {
  const temporaryRoot = fs.mkdtempSync(path.join(os.tmpdir(), "bookflow-georef-"));
  const fixtureSource = path.join(temporaryRoot, "source");
  const fixtureOutput = path.join(temporaryRoot, "output");
  const names = ["provinces.json", "localities.json", "manifest.json"];
  fs.mkdirSync(fixtureSource);
  for (const name of names) {
    fs.copyFileSync(path.join(sourcePath, name), path.join(fixtureSource, name));
  }
  try {
    callback(fixtureSource, fixtureOutput);
  } finally {
    fs.rmSync(temporaryRoot, { recursive: true, force: true });
  }
}

function readFixtureJson<T>(sourceDirectory: string, fileName: string) {
  return JSON.parse(fs.readFileSync(path.join(sourceDirectory, fileName), "utf8")) as T;
}

describe("geographic catalog preparation", () => {
  it("repeats deterministically and copies the validated snapshot byte-for-byte", () => {
    withFixture((sourceDirectory, outputDirectory) => {
      runPreparation(sourceDirectory, outputDirectory);
      const firstOutput = ["provinces.json", "localities.json", "manifest.json"].map((name) =>
        fs.readFileSync(path.join(outputDirectory, name)),
      );
      runPreparation(sourceDirectory, outputDirectory);
      const secondOutput = ["provinces.json", "localities.json", "manifest.json"].map((name) =>
        fs.readFileSync(path.join(outputDirectory, name)),
      );
      expect(secondOutput).toEqual(firstOutput);
      expect(fs.readFileSync(path.join(outputDirectory, "provinces.json"))).toEqual(
        fs.readFileSync(path.join(sourceDirectory, "provinces.json")),
      );
      expect(fs.readFileSync(path.join(outputDirectory, "localities.json"))).toEqual(
        fs.readFileSync(path.join(sourceDirectory, "localities.json")),
      );
      const manifest = readFixtureJson<Record<string, unknown>>(outputDirectory, "manifest.json");
      expect(manifest.license).toBe("CC BY 4.0");
      expect(manifest.attribution).toBe("Servicio Georef – argentina.gob.ar/georef");
      expect(manifest.modified).toBe(true);
      expect(manifest.raw_sha256).toEqual(
        readFixtureJson<Record<string, unknown>>(sourceDirectory, "manifest.json").raw_sha256,
      );
    });
  });

  it.each([
    [
      "provinces",
      "actual record counts do not match",
      (sourceDirectory: string) => {
        const provinces = readFixtureJson<unknown[]>(sourceDirectory, "provinces.json");
        provinces.push(provinces[0]);
        fs.writeFileSync(path.join(sourceDirectory, "provinces.json"), JSON.stringify(provinces));
        updateNormalizedChecksum(sourceDirectory, "provinces.json");
      },
    ],
    [
      "localities",
      "actual record counts do not match",
      (sourceDirectory: string) => {
        const localities = readFixtureJson<unknown[]>(sourceDirectory, "localities.json");
        localities.push(localities[0]);
        fs.writeFileSync(path.join(sourceDirectory, "localities.json"), JSON.stringify(localities));
        updateNormalizedChecksum(sourceDirectory, "localities.json");
      },
    ],
  ])(
    "rejects an inconsistent actual %s count independently of manifest checksums",
    (_label, reason, mutate) => {
      withFixture((sourceDirectory, outputDirectory) => {
        mutate(sourceDirectory);
        expectPreparationFailure(sourceDirectory, outputDirectory, reason);
      });
    },
  );

  it.each([
    ["missing source files", "provinces.json", "ENOENT"],
    ["malformed JSON", "provinces.json", "provinces.json is not valid JSON"],
  ])("rejects %s with no output", (_label, fileName, reason) => {
    withFixture((sourceDirectory, outputDirectory) => {
      if (reason === "ENOENT") {
        fs.rmSync(path.join(sourceDirectory, fileName));
      } else {
        fs.writeFileSync(path.join(sourceDirectory, fileName), "{");
      }
      expectPreparationFailure(sourceDirectory, outputDirectory, reason);
    });
  });

  it.each([
    [
      "incorrect snapshot identity",
      (sourceDirectory: string) => {
        const manifestPath = path.join(sourceDirectory, "manifest.json");
        const manifest = readFixtureJson<Record<string, unknown>>(sourceDirectory, "manifest.json");
        manifest.snapshot_id = "wrong-snapshot";
        fs.writeFileSync(manifestPath, JSON.stringify(manifest));
      },
      "unexpected snapshot",
    ],
    [
      "invalid identifier type",
      (sourceDirectory: string) => {
        const provinces = readFixtureJson<Array<Record<string, unknown>>>(
          sourceDirectory,
          "provinces.json",
        );
        provinces[0].id = 6;
        fs.writeFileSync(path.join(sourceDirectory, "provinces.json"), JSON.stringify(provinces));
        updateNormalizedChecksum(sourceDirectory, "provinces.json");
      },
      "province[0].id must be a non-empty string",
    ],
    [
      "duplicate province identifiers",
      (sourceDirectory: string) => {
        const provinces = readFixtureJson<Array<Record<string, unknown>>>(
          sourceDirectory,
          "provinces.json",
        );
        provinces[1].id = provinces[0].id;
        fs.writeFileSync(path.join(sourceDirectory, "provinces.json"), JSON.stringify(provinces));
        updateNormalizedChecksum(sourceDirectory, "provinces.json");
      },
      "duplicate province id",
    ],
    [
      "duplicate locality identifiers",
      (sourceDirectory: string) => {
        const localities = readFixtureJson<Array<Record<string, unknown>>>(
          sourceDirectory,
          "localities.json",
        );
        localities[1].id = localities[0].id;
        fs.writeFileSync(path.join(sourceDirectory, "localities.json"), JSON.stringify(localities));
        updateNormalizedChecksum(sourceDirectory, "localities.json");
      },
      "duplicate locality id",
    ],
    [
      "invalid province/locality relationships",
      (sourceDirectory: string) => {
        const localities = readFixtureJson<Array<Record<string, unknown>>>(
          sourceDirectory,
          "localities.json",
        );
        localities[0].province_id = "00";
        fs.writeFileSync(path.join(sourceDirectory, "localities.json"), JSON.stringify(localities));
        updateNormalizedChecksum(sourceDirectory, "localities.json");
      },
      "references unknown province 00",
    ],
    [
      "normalized checksum mismatches",
      (sourceDirectory: string) => {
        const provincesPath = path.join(sourceDirectory, "provinces.json");
        fs.writeFileSync(provincesPath, `${fs.readFileSync(provincesPath, "utf8")}\n`);
      },
      "provinces.json normalized checksum does not match",
    ],
    [
      "missing required manifest metadata",
      (sourceDirectory: string) => {
        const manifest = readFixtureJson<Record<string, unknown>>(sourceDirectory, "manifest.json");
        delete manifest.attribution;
        fs.writeFileSync(path.join(sourceDirectory, "manifest.json"), JSON.stringify(manifest));
      },
      "manifest licensing, attribution, or modification notice is incomplete",
    ],
  ])("rejects %s with the expected reason", (_label, mutate, reason) => {
    withFixture((sourceDirectory, outputDirectory) => {
      mutate(sourceDirectory);
      expectPreparationFailure(sourceDirectory, outputDirectory, reason);
    });
  });

  it("preserves leading-zero identifiers", () => {
    withFixture((sourceDirectory, outputDirectory) => {
      runPreparation(sourceDirectory, outputDirectory);
      const provinces = readFixtureJson<Array<{ id: string }>>(outputDirectory, "provinces.json");
      const localities = readFixtureJson<Array<{ id: string; province_id: string }>>(
        outputDirectory,
        "localities.json",
      );
      expect(provinces[0].id).toBe("06");
      expect(localities.some((locality) => locality.province_id === "06")).toBe(true);
      expect(typeof provinces[0].id).toBe("string");
      expect(typeof localities[0].id).toBe("string");
    });
  });
});
