/* global console, process */

import { createHash } from "node:crypto";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";

const scriptDirectory = path.dirname(fileURLToPath(import.meta.url));
const repositoryRoot = path.resolve(scriptDirectory, "../..");
const expectedSnapshot = "georef-v2.0-2026-12-16";
const expectedCounts = { provinces: 24, localities: 4028 };

const sourceDirectory = path.resolve(
  process.env.GEOREF_SOURCE_DIR ?? path.join(repositoryRoot, "backend/data/georef"),
);
const outputDirectory = path.resolve(
  process.env.GEOREF_OUTPUT_DIR ?? path.join(repositoryRoot, "frontend/public/generated/georef"),
);

function sha256(bytes) {
  return createHash("sha256").update(bytes).digest("hex");
}

function fail(message) {
  throw new Error(`georef preparation failed: ${message}`);
}

function requireString(value, label) {
  if (typeof value !== "string" || value.length === 0) {
    fail(`${label} must be a non-empty string`);
  }
}

function parseJson(bytes, label) {
  try {
    return JSON.parse(bytes.toString("utf8"));
  } catch (error) {
    fail(`${label} is not valid JSON (${error.message})`);
  }
}

function validateCatalog(provinces, localities, manifest, bytes) {
  if (!Array.isArray(provinces) || !Array.isArray(localities)) {
    fail("province and locality catalogs must be arrays");
  }
  if (manifest.snapshot_id !== expectedSnapshot) {
    fail(`unexpected snapshot ${manifest.snapshot_id}`);
  }
  if (manifest.schema_version !== 1) {
    fail("unsupported manifest schema version");
  }
  if (
    manifest.record_counts?.provinces !== expectedCounts.provinces ||
    manifest.record_counts?.localities !== expectedCounts.localities
  ) {
    fail("manifest record counts do not match the accepted snapshot");
  }
  if (
    provinces.length !== expectedCounts.provinces ||
    localities.length !== expectedCounts.localities
  ) {
    fail(
      `actual record counts do not match the accepted snapshot (provinces=${provinces.length}, localities=${localities.length})`,
    );
  }
  if (
    manifest.license !== "CC BY 4.0" ||
    manifest.attribution !== "Servicio Georef – argentina.gob.ar/georef" ||
    manifest.modified !== true
  ) {
    fail("manifest licensing, attribution, or modification notice is incomplete");
  }
  if (
    typeof manifest.raw_sha256?.provincias_json !== "string" ||
    typeof manifest.raw_sha256?.localidades_json !== "string"
  ) {
    fail("historical raw checksum declarations are missing");
  }

  const provinceIds = new Set();
  for (const [index, province] of provinces.entries()) {
    requireString(province?.id, `province[${index}].id`);
    requireString(province?.name, `province[${index}].name`);
    if (provinceIds.has(province.id)) {
      fail(`duplicate province id ${province.id}`);
    }
    provinceIds.add(province.id);
  }

  const localityIds = new Set();
  for (const [index, locality] of localities.entries()) {
    for (const field of [
      "id",
      "province_id",
      "name",
      "department_id",
      "department_name",
      "category",
    ]) {
      requireString(locality?.[field], `locality[${index}].${field}`);
    }
    if (localityIds.has(locality.id)) {
      fail(`duplicate locality id ${locality.id}`);
    }
    if (!provinceIds.has(locality.province_id)) {
      fail(`locality ${locality.id} references unknown province ${locality.province_id}`);
    }
    localityIds.add(locality.id);
  }

  if (sha256(bytes.provinces) !== manifest.normalized_sha256?.provinces_json) {
    fail("provinces.json normalized checksum does not match the manifest");
  }
  if (sha256(bytes.localities) !== manifest.normalized_sha256?.localities_json) {
    fail("localities.json normalized checksum does not match the manifest");
  }
}

export async function prepareGeoref() {
  const names = ["provinces.json", "localities.json", "manifest.json"];
  const bytes = Object.fromEntries(
    await Promise.all(
      names.map(async (name) => [name, await readFile(path.join(sourceDirectory, name))]),
    ),
  );
  const provinces = parseJson(bytes["provinces.json"], "provinces.json");
  const localities = parseJson(bytes["localities.json"], "localities.json");
  const manifest = parseJson(bytes["manifest.json"], "manifest.json");

  validateCatalog(provinces, localities, manifest, {
    provinces: bytes["provinces.json"],
    localities: bytes["localities.json"],
  });

  await mkdir(outputDirectory, { recursive: true });
  await Promise.all(names.map((name) => writeFile(path.join(outputDirectory, name), bytes[name])));
  return {
    snapshot: manifest.snapshot_id,
    provinces: provinces.length,
    localities: localities.length,
    normalizedSha256: {
      provinces: sha256(bytes["provinces.json"]),
      localities: sha256(bytes["localities.json"]),
    },
    outputDirectory,
  };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  prepareGeoref()
    .then((result) => {
      console.log(
        `Prepared ${result.provinces} provinces and ${result.localities} localities from ${result.snapshot}.`,
      );
      console.log(`Output: ${result.outputDirectory}`);
      console.log(`provinces.json sha256: ${result.normalizedSha256.provinces}`);
      console.log(`localities.json sha256: ${result.normalizedSha256.localities}`);
    })
    .catch((error) => {
      console.error(error.message);
      process.exitCode = 1;
    });
}
