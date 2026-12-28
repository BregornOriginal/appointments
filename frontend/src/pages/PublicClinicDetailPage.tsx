import { useEffect, useMemo, useState } from "react";
import { Link, useParams } from "react-router";
import { getPublicAvailability, getPublicClinicDetail } from "../lib/api";
import { ApiClientError } from "../lib/apiClient";
import type { PublicAvailabilityResponse, PublicClinicDetail } from "../types/api";

function formatPrice(cents: number, currency: string): string {
  const amount = cents / 100;
  return new Intl.NumberFormat("es-AR", {
    style: "currency",
    currency,
    maximumFractionDigits: 0
  }).format(amount);
}

function formatSlotTime(isoInstant: string, timezone: string): string {
  return new Intl.DateTimeFormat("es-AR", {
    timeZone: timezone,
    hour: "2-digit",
    minute: "2-digit",
    hour12: false
  }).format(new Date(isoInstant));
}

function tomorrowIsoDate(): string {
  const dt = new Date(Date.now() + 24 * 60 * 60 * 1000);
  const y = dt.getFullYear();
  const m = String(dt.getMonth() + 1).padStart(2, "0");
  const d = String(dt.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

export function PublicClinicDetailPage() {
  const { slug = "" } = useParams();
  const [clinic, setClinic] = useState<PublicClinicDetail | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  // Availability lookup (Phase 4)
  const [selectedServiceId, setSelectedServiceId] = useState("");
  const [selectedProfId, setSelectedProfId] = useState("");
  const [selectedDate, setSelectedDate] = useState(tomorrowIsoDate);
  const [availability, setAvailability] = useState<PublicAvailabilityResponse | null>(null);
  const [availLoading, setAvailLoading] = useState(false);
  const [availError, setAvailError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    setLoading(true);
    setError(null);

    void getPublicClinicDetail(slug)
      .then((data) => {
        if (!active) return;
        setClinic(data);
        const firstService = data.services[0]?.public_id ?? "";
        setSelectedServiceId(firstService);
        const matchingProf = data.professionals.find((p) => p.service_public_ids.includes(firstService));
        setSelectedProfId(matchingProf?.public_id ?? data.professionals[0]?.public_id ?? "");
      })
      .catch(() => {
        if (active) setError("Clínica no encontrada o no publicada.");
      })
      .finally(() => {
        if (active) setLoading(false);
      });

    return () => {
      active = false;
    };
  }, [slug]);

  const matchingProfessionals = useMemo(() => {
    if (!clinic) return [];
    if (!selectedServiceId) return clinic.professionals;
    return clinic.professionals.filter((p) => p.service_public_ids.includes(selectedServiceId));
  }, [clinic, selectedServiceId]);

  useEffect(() => {
    if (
      matchingProfessionals.length > 0 &&
      !matchingProfessionals.some((p) => p.public_id === selectedProfId)
    ) {
      setSelectedProfId(matchingProfessionals[0].public_id);
    }
  }, [matchingProfessionals, selectedProfId]);

  useEffect(() => {
    if (!clinic || !selectedServiceId || !selectedProfId || !selectedDate) {
      setAvailability(null);
      return;
    }
    if (!matchingProfessionals.some((p) => p.public_id === selectedProfId)) {
      setAvailability(null);
      return;
    }

    let active = true;
    setAvailLoading(true);
    setAvailError(null);

    void getPublicAvailability(clinic.slug, {
      professional_public_id: selectedProfId,
      service_public_id: selectedServiceId,
      date: selectedDate
    })
      .then((res) => {
        if (active) setAvailability(res);
      })
      .catch((err) => {
        if (active) {
          setAvailability(null);
          setAvailError(err instanceof ApiClientError ? err.message : "No se pudo consultar la disponibilidad.");
        }
      })
      .finally(() => {
        if (active) setAvailLoading(false);
      });

    return () => {
      active = false;
    };
  }, [clinic, selectedServiceId, selectedProfId, selectedDate, matchingProfessionals]);

  if (loading) return <p className="text-sm text-slate-500">Cargando información de la clínica...</p>;

  if (error || !clinic) {
    return (
      <div className="space-y-4">
        <div role="alert" className="rounded-lg border border-rose-200 bg-rose-50 p-4 text-sm text-rose-800">
          {error ?? "Clínica no disponible."}
        </div>
        <Link to="/" className="text-sm font-medium text-sky-700 hover:underline">
          ← Volver al directorio
        </Link>
      </div>
    );
  }

  const servicesById = new Map(clinic.services.map((s) => [s.public_id, s]));

  return (
    <div className="space-y-8">
      <div className="space-y-2">
        <Link to="/" className="text-sm font-medium text-sky-700 hover:underline">
          ← Volver al directorio
        </Link>
        <h1 className="text-2xl font-semibold text-slate-900">{clinic.name}</h1>
        <p className="text-sm text-slate-600">
          {[clinic.address_line, clinic.city, clinic.province].filter(Boolean).join(" · ")}
          {clinic.phone ? ` · Tel: ${clinic.phone}` : ""}
        </p>
        {clinic.description && <p className="max-w-3xl text-sm text-slate-700">{clinic.description}</p>}
      </div>

      {clinic.services.length > 0 && clinic.professionals.length > 0 && (
        <section
          aria-label="Consultar horarios disponibles"
          className="rounded-xl border border-sky-200 bg-white p-6 shadow-sm space-y-4"
        >
          <div>
            <h2 className="text-lg font-semibold text-slate-900">Consultar horarios disponibles</h2>
            <p className="text-xs text-slate-500">
              Horarios expresados en zona horaria de la clínica ({clinic.timezone}). Horizonte de consulta:{" "}
              {clinic.availability_horizon_days} días · Intervalo cada {clinic.slot_interval_minutes} min.
            </p>
          </div>

          <div className="grid gap-3 md:grid-cols-3">
            <div>
              <label htmlFor="avail-service" className="block text-xs font-medium text-slate-700">
                Servicio
              </label>
              <select
                id="avail-service"
                value={selectedServiceId}
                onChange={(e) => setSelectedServiceId(e.target.value)}
                className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
              >
                {clinic.services.map((svc) => (
                  <option key={svc.public_id} value={svc.public_id}>
                    {svc.name} ({svc.duration_minutes} min)
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label htmlFor="avail-prof" className="block text-xs font-medium text-slate-700">
                Profesional
              </label>
              <select
                id="avail-prof"
                value={selectedProfId}
                onChange={(e) => setSelectedProfId(e.target.value)}
                className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
              >
                {matchingProfessionals.map((prof) => (
                  <option key={prof.public_id} value={prof.public_id}>
                    {prof.full_name} — {prof.specialty}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label htmlFor="avail-date" className="block text-xs font-medium text-slate-700">
                Fecha
              </label>
              <input
                id="avail-date"
                type="date"
                value={selectedDate}
                onChange={(e) => setSelectedDate(e.target.value)}
                className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
              />
            </div>
          </div>

          {availLoading && <p className="text-sm text-slate-500">Calculando horarios disponibles...</p>}
          {availError && (
            <div role="alert" className="rounded-lg border border-rose-200 bg-rose-50 p-3 text-sm text-rose-800">
              {availError}
            </div>
          )}

          {!availLoading && !availError && availability && (
            <div className="space-y-2">
              {!availability.within_horizon ? (
                <p className="text-sm text-amber-800">
                  La fecha seleccionada está fuera del horizonte de disponibilidad (máximo hasta{" "}
                  <strong>{availability.max_available_date}</strong>).
                </p>
              ) : availability.slots.length === 0 ? (
                <p className="text-sm text-slate-500">
                  No hay horarios disponibles para esta fecha. Probá con otro día o profesional.
                </p>
              ) : (
                <>
                  <div className="flex flex-wrap gap-2">
                    {availability.slots.map((slot) => (
                      <span
                        key={slot.starts_at}
                        className="rounded-lg border border-sky-200 bg-sky-50 px-3 py-1.5 font-mono text-xs font-medium text-sky-900"
                      >
                        {formatSlotTime(slot.starts_at, availability.timezone)} –{" "}
                        {formatSlotTime(slot.ends_at, availability.timezone)}
                      </span>
                    ))}
                  </div>
                  <p className="text-xs text-slate-500">
                    Vista de disponibilidad (Fase 4). La reserva online de turnos se habilitará en Fase 5.
                  </p>
                </>
              )}
            </div>
          )}
        </section>
      )}

      <section className="space-y-3">
        <h2 className="text-lg font-semibold text-slate-900">Servicios ofrecidos</h2>
        {clinic.services.length === 0 ? (
          <p className="text-sm text-slate-500">Esta clínica aún no publicó servicios activos.</p>
        ) : (
          <div className="grid gap-4 md:grid-cols-2">
            {clinic.services.map((svc) => (
              <div key={svc.public_id} className="rounded-xl border border-slate-200 bg-white p-4 shadow-sm">
                <div className="flex items-start justify-between gap-2">
                  <h3 className="font-semibold text-slate-900">{svc.name}</h3>
                  <span className="text-sm font-semibold text-sky-800">
                    {formatPrice(svc.price_cents, svc.currency)}
                  </span>
                </div>
                <p className="mt-1 text-xs text-slate-500">Duración: {svc.duration_minutes} minutos</p>
                {svc.description && <p className="mt-2 text-sm text-slate-600">{svc.description}</p>}
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="space-y-3">
        <h2 className="text-lg font-semibold text-slate-900">Equipo profesional</h2>
        {clinic.professionals.length === 0 ? (
          <p className="text-sm text-slate-500">Esta clínica aún no cargó profesionales activos.</p>
        ) : (
          <div className="grid gap-4 md:grid-cols-2">
            {clinic.professionals.map((prof) => (
              <div key={prof.public_id} className="rounded-xl border border-slate-200 bg-white p-4 shadow-sm">
                <h3 className="font-semibold text-slate-900">{prof.full_name}</h3>
                <p className="text-xs font-medium text-sky-700">
                  {prof.specialty}
                  {prof.license_number ? ` · Matrícula: ${prof.license_number}` : ""}
                </p>
                {prof.bio && <p className="mt-2 text-sm text-slate-600">{prof.bio}</p>}
                {prof.service_public_ids.length > 0 && (
                  <div className="mt-3 flex flex-wrap gap-1.5">
                    {prof.service_public_ids.map((id) => {
                      const svc = servicesById.get(id);
                      if (!svc) return null;
                      return (
                        <span
                          key={id}
                          className="rounded-full bg-slate-100 px-2.5 py-0.5 text-xs text-slate-700"
                        >
                          {svc.name}
                        </span>
                      );
                    })}
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
