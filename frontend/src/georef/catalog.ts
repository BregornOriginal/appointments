export interface GeographicProvince {
  id: string;
  name: string;
}

export interface GeographicLocality {
  id: string;
  province_id: string;
  name: string;
  department_id: string;
  department_name: string;
  category: string;
}

export interface GeographicCatalog {
  provinces: GeographicProvince[];
  localities: GeographicLocality[];
}

async function loadJson<T>(fetchImpl: typeof fetch, assetPath: string): Promise<T> {
  const response = await fetchImpl(assetPath);
  if (!response.ok) {
    throw new Error(`geographic catalog request failed: ${response.status} ${response.statusText}`);
  }
  return (await response.json()) as T;
}

export async function loadGeographicCatalog(
  fetchImpl: typeof fetch = fetch,
): Promise<GeographicCatalog> {
  const [provinces, localities] = await Promise.all([
    loadJson<GeographicProvince[]>(fetchImpl, "/generated/georef/provinces.json"),
    loadJson<GeographicLocality[]>(fetchImpl, "/generated/georef/localities.json"),
  ]);
  if (!Array.isArray(provinces) || !Array.isArray(localities)) {
    throw new Error("geographic catalog response must contain province and locality arrays");
  }
  return { provinces, localities };
}
