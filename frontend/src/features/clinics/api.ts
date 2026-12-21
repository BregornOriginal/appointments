import { apiRequest, type RequestOptions } from "../../lib/apiClient";
import type { ClinicDetail, ClinicSummary } from "../../types/api";

export function listPublishedClinics(
  options?: Pick<RequestOptions, "baseUrl" | "fetchImpl">
): Promise<ClinicSummary[]> {
  return apiRequest<ClinicSummary[]>("/clinics", {
    method: "GET",
    ...options
  });
}

export function getClinicDetail(
  slug: string,
  options?: Pick<RequestOptions, "baseUrl" | "fetchImpl">
): Promise<ClinicDetail> {
  return apiRequest<ClinicDetail>(`/clinics/${encodeURIComponent(slug)}`, {
    method: "GET",
    ...options
  });
}
