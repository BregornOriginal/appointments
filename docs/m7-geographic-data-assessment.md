# BookFlow M7 — Georef Geographic Data Assessment

**Status: M7.3 accepted snapshot evidence; no runtime Georef dependency is used.**

## Source, license, and retrieval

Official source and documentation:

- https://www.argentina.gob.ar/georef
- https://www.argentina.gob.ar/georef/descarga-de-la-base-completa
- https://www.argentina.gob.ar/georef/condiciones-de-uso-y-licencia
- `https://apis.datos.gob.ar/georef/api/v2.0/provincias.json`
- `https://apis.datos.gob.ar/georef/api/v2.0/localidades.json`

The official pages describe Georef as Argentina's address and territorial-unit normalization service and publish direct JSON/CSV/GeoJSON/NDJSON downloads. The conditions page states CC BY 4.0, mandatory attribution to “Servicio Georef – argentina.gob.ar/georef”, modification notices when redistributing changed data, responsible use, quotas, and no continuity guarantee. Therefore ordinary BookFlow queries must use an offline snapshot, not Georef at runtime.

Retrieved on **2026-12-16** into a separate temporary research directory. The first PowerShell attempt was blocked by its insecure-redirect safeguard; the same official URLs succeeded on retry with that redirect explicitly allowed. Raw files are not tracked in Git.

| Resource | Format | Bytes | SHA-256 |
|---|---:|---:|---|
| `provincias.json` | JSON | 5,238 | `1da5632e8e2e3ba642e53e13159c3696126c4c6e2b8055f71a5aee01b8a9a444` |
| `localidades.json` | JSON | 1,448,637 | `1513bfeacbcffe535faa552a23e0af39935c97fc2a5dd7767a4a92621f105a74` |

No separate publication/version number was exposed in the retrieved JSON or download page. Retrieval time and checksums are the reproducibility anchor for this assessment; a future manifest must also record HTTP metadata when available.

## Actual schema and counts

`provincias.json` has 24 records with `id`, `nombre`, `nombre_completo`, `fuente`, `categoria`, `centroide`, `iso_id`, and `iso_nombre`. `localidades.json` has 4,028 records. Inspected locality records contain `id`, `nombre`, `provincia`, and often `departamento`, `gobierno_local`, `localidad_censal`, `categoria`, and `centroide`. The 4,028 locality IDs are unique; 938 begin with `0`, so IDs must remain strings.

All 24 province IDs have locality records, including CABA (49), Buenos Aires (889), Córdoba (515), and Santa Fe (386). The province list is 23 provinces plus CABA.

## Verified representative records

| Query | ID | Province | Department/equivalent | Category |
|---|---|---|---|---|
| Bella Vista | `0676001001` | `06` Buenos Aires | `06760` San Miguel | locality record |
| San Miguel | `06760010` | `06` Buenos Aires | `06760` San Miguel | locality record |
| La Plata | `06441030` | `06` Buenos Aires | `06441` La Plata | locality record |
| Córdoba | `14014010` | `14` Córdoba | `14014` Capital | locality record |
| Rosario | `82084270` | `82` Santa Fe | `82084` Rosario | locality record |
| CABA example | `02014010` | `02` CABA | `02014` Comuna 2 | componente de localidad compuesta |

The retrieved locality resource returns no record whose name is exactly `Ciudad Autónoma de Buenos Aires`; CABA is a province-level record (`02`) and the locality resource contains entities/components such as `Ciudad de Buenos Aires`, Flores, Palermo, and Recoleta. Product must explicitly decide whether CABA can be province-only or requires a selected CABA entity/component.

## Quality and semantic findings

- 321 locality names are duplicated across provinces; 154 name/province groups contain multiple records. `San Miguel` appears six times overall and twice in Buenos Aires; `Bella Vista` appears three times; `La Plata` and `Córdoba` each appear twice.
- All inspected records had core IDs, names, and province references; no missing core fields were found.
- Accents/non-ASCII are present: `Napaleofú`, `Lobería`, `Maipú`, and `San Clemente del Tuyú`.
- Department/equivalent references are available for disambiguation.
- Categories include `Localidad simple`, `Entidad`, and `Componente de localidad compuesta`; this is not automatically equivalent to a patient-facing city/locality list.

Recommendation: use `/localidades` only after approving category inclusion. Store official locality ID, display name, province ID, and department/equivalent label. Do not substitute municipalities, departments, governments-locales, localidades censales, or asentamientos. UI selection must use IDs and show disambiguating context.

## Snapshot lifecycle

Use a versioned manifest and normalized artifact, not runtime synchronization:

```json
{
  "schema_version": 1,
  "source": "Servicio Georef – argentina.gob.ar/georef",
  "source_urls": ["...provincias.json", "...localidades.json"],
  "retrieved_at": "2026-12-16T...Z",
  "raw_sha256": {"provincias.json": "...", "localidades.json": "..."},
  "normalized_sha256": "...",
  "license": "CC BY 4.0",
  "attribution": "Servicio Georef – argentina.gob.ar/georef",
  "modified": true
}
```

The exact retrieval time and normalized checksum are not guessed; they are populated by the future controlled acquisition. Validation must check JSON shape, string IDs, 24-province coverage, uniqueness, province references, approved categories, Unicode preservation, and deterministic order before an atomic import. Imports are idempotent by official ID and snapshot version. Retired records become unavailable for new selection, never deleted while referenced. Official ID changes require an explicit mapping and operator approval. No importer is implemented here.

## Open geographic decisions

1. Which Georef categories are patient-facing localities?
2. What is the explicit CABA selection rule?
3. Which department/equivalent label is shown?
4. Where is the versioned artifact stored and reviewed?
5. Who owns refresh and correction approval?
