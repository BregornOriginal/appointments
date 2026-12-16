/* eslint-disable react-hooks/set-state-in-effect */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ApiError,
  getProfessionalSchedule,
  listProfessionals,
  replaceProfessionalSchedule,
} from "../api/client";
import type { Professional, ScheduleInterval, WeeklySchedule } from "../api/client";
import { useOperationalClinic } from "./OperationalClinicContext";
import {
  normalizeScheduleIntervals,
  normalizeScheduleForBackend,
  displayTime,
  displayScheduleTime,
  scheduleIntervalsEqual,
  validateScheduleIntervals,
  WEEKDAYS,
} from "./scheduleValidation";

function errorText(cause: unknown): string {
  if (cause && typeof cause === "object" && "message" in cause) return String(cause.message);
  return "The weekly schedule could not be loaded.";
}

async function loadAllProfessionals(
  clinicId: string,
  valid: () => boolean,
): Promise<Professional[]> {
  const result: Professional[] = [];
  const seen = new Set<string>();
  let cursor: string | undefined;
  for (;;) {
    const page = await listProfessionals(clinicId, cursor);
    if (!valid()) return result;
    result.push(...page.items);
    if (!page.next_cursor) return result;
    if (seen.has(page.next_cursor))
      throw new Error("Professional pagination returned a repeated cursor.");
    seen.add(page.next_cursor);
    cursor = page.next_cursor;
  }
}

const emptySchedule: WeeklySchedule = { clinic_id: "", professional_id: "", intervals: [] };

export function ScheduleManagement({ onCatalogChanged }: { onCatalogChanged?: () => void }) {
  const context = useOperationalClinic();
  const {
    selectedClinicId,
    clinic,
    capabilities,
    professionalId,
    professionalName,
    professionalError,
    refresh,
  } = context;
  const ownerOrSecretary = capabilities.readAllSchedules;
  const canManage = capabilities.manageSchedules;
  const generation = useRef(0);
  const scheduleGeneration = useRef(0);
  const mounted = useRef(true);
  const [professionals, setProfessionals] = useState<Professional[]>([]);
  const [professionalsLoading, setProfessionalsLoading] = useState(false);
  const [professionalLoadError, setProfessionalLoadError] = useState<string>();
  const [selectedProfessionalId, setSelectedProfessionalId] = useState<string>();
  const [baseline, setBaseline] = useState<WeeklySchedule>(emptySchedule);
  const [authoritativeKey, setAuthoritativeKey] = useState<string>();
  const [draft, setDraft] = useState<ScheduleInterval[]>([]);
  const [loading, setLoading] = useState(false);
  const [pending, setPending] = useState(false);
  const pendingRef = useRef(false);
  const [error, setError] = useState<string>();
  const [message, setMessage] = useState<string>();

  const targetProfessionalId = ownerOrSecretary
    ? selectedProfessionalId
    : (professionalId ?? undefined);
  const selectedProfessional = professionals.find(
    (item) => item.professional_id === targetProfessionalId,
  );
  const dirty = !scheduleIntervalsEqual(draft, baseline.intervals);
  const scheduleKey =
    selectedClinicId && targetProfessionalId
      ? `${selectedClinicId}:${targetProfessionalId}`
      : undefined;

  useEffect(
    () => () => {
      mounted.current = false;
      generation.current += 1;
      scheduleGeneration.current += 1;
    },
    [],
  );
  useEffect(() => {
    mounted.current = true;
    generation.current += 1;
    setProfessionals([]);
    setSelectedProfessionalId(undefined);
    setBaseline({ ...emptySchedule, clinic_id: selectedClinicId ?? "" });
    setAuthoritativeKey(undefined);
    setDraft([]);
    setError(undefined);
    setMessage(undefined);
    if (!ownerOrSecretary || !selectedClinicId) return;
    const request = ++generation.current;
    setProfessionalsLoading(true);
    setProfessionalLoadError(undefined);
    void loadAllProfessionals(
      selectedClinicId,
      () => request === generation.current && mounted.current,
    )
      .then((items) => {
        if (request !== generation.current || !mounted.current) return;
        setProfessionals(items);
      })
      .catch((cause) => {
        if (request === generation.current && mounted.current)
          setProfessionalLoadError(errorText(cause));
      })
      .finally(() => {
        if (request === generation.current && mounted.current) setProfessionalsLoading(false);
      });
  }, [ownerOrSecretary, selectedClinicId]);

  const loadSchedule = useCallback(
    async (clinicId: string, id: string) => {
      const request = ++scheduleGeneration.current;
      setLoading(true);
      setError(undefined);
      setMessage(undefined);
      setBaseline({ ...emptySchedule, clinic_id: clinicId, professional_id: id });
      setDraft([]);
      try {
        const value = await getProfessionalSchedule(clinicId, id);
        if (request !== scheduleGeneration.current || !mounted.current) return;
        if (value.clinic_id !== clinicId || value.professional_id !== id)
          throw new Error("The schedule response did not match the selected resource.");
        setBaseline(value);
        setDraft(value.intervals);
        setAuthoritativeKey(`${clinicId}:${id}`);
      } catch (cause) {
        if (request === scheduleGeneration.current && mounted.current) {
          setAuthoritativeKey(undefined);
          setError(errorText(cause));
          if (cause instanceof ApiError && (cause.status === 403 || cause.status === 404))
            refresh();
        }
      } finally {
        if (request === scheduleGeneration.current && mounted.current) setLoading(false);
      }
    },
    [refresh],
  );

  useEffect(() => {
    scheduleGeneration.current += 1;
    setBaseline({
      ...emptySchedule,
      clinic_id: selectedClinicId ?? "",
      professional_id: targetProfessionalId ?? "",
    });
    setAuthoritativeKey(undefined);
    setDraft([]);
    setError(undefined);
    setMessage(undefined);
    if (selectedClinicId && targetProfessionalId)
      void loadSchedule(selectedClinicId, targetProfessionalId);
  }, [loadSchedule, selectedClinicId, targetProfessionalId]);

  function chooseProfessional(id: string) {
    if (id === selectedProfessionalId) return;
    if (dirty && !window.confirm("Discard unsaved schedule changes?")) return;
    scheduleGeneration.current += 1;
    setSelectedProfessionalId(id || undefined);
    setBaseline({ ...emptySchedule, clinic_id: selectedClinicId ?? "", professional_id: id });
    setDraft([]);
    setError(undefined);
    setMessage(undefined);
  }
  function updateInterval(index: number, field: keyof ScheduleInterval, value: string) {
    setDraft((current) =>
      current.map((item, itemIndex) =>
        itemIndex === index
          ? { ...item, [field]: field === "day_of_week" ? Number(value) : value }
          : item,
      ),
    );
  }
  function addInterval() {
    setDraft((current) => [...current, { day_of_week: 1, start_time: "10:01", end_time: "11:01" }]);
  }
  function removeInterval(index: number) {
    setDraft((current) => current.filter((_, itemIndex) => itemIndex !== index));
  }
  function cancelDraft() {
    scheduleGeneration.current += 1;
    setDraft(baseline.intervals);
    setError(undefined);
    setMessage("Unsaved changes discarded.");
  }
  async function save() {
    if (pendingRef.current || !selectedClinicId || !targetProfessionalId) return;
    const validation = validateScheduleIntervals(draft);
    if (validation) {
      setError(validation);
      return;
    }
    if (
      draft.length === 0 &&
      !window.confirm(
        "Save an empty schedule? This prevents new bookings in these intervals but does not cancel existing appointments.",
      )
    )
      return;
    const normalized = normalizeScheduleForBackend(normalizeScheduleIntervals(draft) ?? []);
    if (!scheduleKey || authoritativeKey !== scheduleKey) {
      setError("Load the authoritative schedule before saving.");
      return;
    }
    pendingRef.current = true;
    setPending(true);
    setError(undefined);
    setMessage(undefined);
    const request = ++scheduleGeneration.current;
    const clinicId = selectedClinicId;
    const professional = targetProfessionalId;
    try {
      const value = await replaceProfessionalSchedule(clinicId, professional, normalized);
      if (request !== scheduleGeneration.current || !mounted.current) {
        onCatalogChanged?.();
        return;
      }
      if (value.clinic_id !== clinicId || value.professional_id !== professional)
        throw new Error("The saved schedule response did not match the selected resource.");
      setBaseline(value);
      setDraft(value.intervals);
      setAuthoritativeKey(scheduleKey);
      setMessage("Weekly schedule saved.");
      onCatalogChanged?.();
    } catch (cause) {
      if (request === scheduleGeneration.current && mounted.current) setError(errorText(cause));
    } finally {
      pendingRef.current = false;
      if (request === scheduleGeneration.current && mounted.current) setPending(false);
    }
  }

  const grouped = useMemo(
    () =>
      WEEKDAYS.map((day) => ({
        ...day,
        intervals: baseline.intervals.filter((item) => item.day_of_week === day.value),
      })),
    [baseline.intervals],
  );
  if (!selectedClinicId) return null;
  if (!ownerOrSecretary && !professionalId)
    return (
      <section className="management-view" aria-labelledby="schedule-title">
        <h3 id="schedule-title">Horarios</h3>
        <p role={professionalError ? "alert" : "status"}>
          {professionalError ??
            (context.loading
              ? "Verificando tu vinculación profesional…"
              : "Tu cuenta no está vinculada a un profesional en esta clínica.")}
        </p>
      </section>
    );
  return (
    <section className="management-view schedule-management" aria-labelledby="schedule-title">
      <h3 id="schedule-title">Horarios</h3>
      <p className="form-hint">
        Horarios locales de la clínica ({clinic?.timezone ?? "zona horaria de la clínica"}). Editá
        las horas en formato HH:mm; los segundos y microsegundos existentes se conservan hasta
        modificar ese campo.
      </p>
      {ownerOrSecretary && (
        <label>
          Profesional
          <select
            value={selectedProfessionalId ?? ""}
            onChange={(event) => chooseProfessional(event.target.value)}
            disabled={professionalsLoading || pending}
          >
            <option value="">Seleccionar profesional</option>
            {professionals.map((item) => (
              <option key={item.professional_id} value={item.professional_id}>
                {item.name} ({item.active ? "activo" : "inactivo"})
              </option>
            ))}
          </select>
        </label>
      )}
      {professionalLoadError && (
        <>
          <p role="alert">{professionalLoadError}</p>
          <button type="button" onClick={() => window.location.reload()}>
            Retry
          </button>
        </>
      )}
      {targetProfessionalId && selectedProfessional && (
        <p>
          Seleccionado: {selectedProfessional.name} (
          {selectedProfessional.active ? "activo" : "inactivo"})
        </p>
      )}
      {targetProfessionalId && !ownerOrSecretary && professionalName && (
        <p>Profesional vinculado: {professionalName}</p>
      )}
      {targetProfessionalId && loading && <p role="status">Cargando horario…</p>}
      {targetProfessionalId && !loading && authoritativeKey === scheduleKey && (
        <>
          {error && <p role="alert">{error}</p>}
          {baseline.intervals.length === 0 ? (
            <p role="status">No weekly coverage is persisted.</p>
          ) : (
            <div className="schedule-week" aria-label="Weekly schedule">
              {grouped.map((day) => (
                <section key={day.value}>
                  <h4>{day.label}</h4>
                  {day.intervals.length === 0 ? (
                    <p>Empty day</p>
                  ) : (
                    <ul>
                      {day.intervals.map((item) => (
                        <li key={`${item.day_of_week}-${item.start_time}-${item.end_time}`}>
                          {displayScheduleTime(item.start_time)} –{" "}
                          {displayScheduleTime(item.end_time)}
                        </li>
                      ))}
                    </ul>
                  )}
                </section>
              ))}
            </div>
          )}
          {canManage && (
            <div className="schedule-editor">
              <h4>{dirty ? "Cambios pendientes" : "Editar horario semanal"}</h4>
              {draft.map((item, index) => (
                <div className="schedule-interval" key={`${index}-${item.day_of_week}`}>
                  <select
                    aria-label={`Day ${index + 1}`}
                    value={item.day_of_week}
                    onChange={(event) => updateInterval(index, "day_of_week", event.target.value)}
                    disabled={pending}
                  >
                    {WEEKDAYS.map((day) => (
                      <option key={day.value} value={day.value}>
                        {day.label}
                      </option>
                    ))}
                  </select>
                  <input
                    aria-label={`Start time ${index + 1}`}
                    value={displayTime(item.start_time)}
                    onChange={(event) => updateInterval(index, "start_time", event.target.value)}
                    disabled={pending}
                    placeholder="HH:mm"
                  />
                  <input
                    aria-label={`End time ${index + 1}`}
                    value={displayTime(item.end_time)}
                    onChange={(event) => updateInterval(index, "end_time", event.target.value)}
                    disabled={pending}
                    placeholder="HH:mm"
                  />
                  <button type="button" onClick={() => removeInterval(index)} disabled={pending}>
                    Quitar
                  </button>
                </div>
              ))}
              <button type="button" onClick={addInterval} disabled={pending}>
                Agregar intervalo
              </button>
              <button type="button" onClick={cancelDraft} disabled={pending || !dirty}>
                Cancelar cambios
              </button>
              <button type="button" onClick={() => void save()} disabled={pending || !dirty}>
                Guardar horario
              </button>
            </div>
          )}
          {message && <p role="status">{message}</p>}
        </>
      )}
      {targetProfessionalId && !loading && authoritativeKey !== scheduleKey && error && (
        <p role="alert">{error}</p>
      )}
      {targetProfessionalId && !loading && authoritativeKey !== scheduleKey && error && (
        <button
          type="button"
          onClick={() => void loadSchedule(selectedClinicId, targetProfessionalId)}
        >
          Retry schedule load
        </button>
      )}
    </section>
  );
}
