import { useCallback, useEffect, useState, type FormEvent } from "react";
import {
  createProfessionalSchedule,
  createProfessionalTimeOff,
  deleteProfessionalSchedule,
  deleteProfessionalTimeOff,
  getClinicCalendar,
  listProfessionalSchedules,
  listProfessionalTimeOffs,
  updateProfessionalSchedule
} from "../lib/api";
import { ApiClientError } from "../lib/apiClient";
import { formatInstantInClinicTimezone } from "../lib/time";
import type {
  ClinicCalendarResponse,
  InstitutionalClinic,
  InstitutionalProfessional,
  ProfessionalScheduleItem,
  ProfessionalTimeOffItem
} from "../types/api";

const DAY_NAMES = ["Domingo", "Lunes", "Martes", "Miércoles", "Jueves", "Viernes", "Sábado"];

function toIsoDate(d: Date): string {
  const year = d.getFullYear();
  const month = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

function addDays(isoDate: string, delta: number): string {
  const [y, m, d] = isoDate.split("-").map(Number);
  const dt = new Date(Date.UTC(y, m - 1, d + delta));
  return dt.toISOString().slice(0, 10);
}

interface ClinicSchedulingPanelProps {
  orgPublicId: string;
  clinic: InstitutionalClinic;
  professionals: InstitutionalProfessional[];
  canMutate: boolean;
  onFeedback: (fb: { type: "ok" | "err"; text: string }) => void;
}

export function ClinicSchedulingPanel({
  orgPublicId,
  clinic,
  professionals,
  canMutate,
  onFeedback
}: ClinicSchedulingPanelProps) {
  const [selectedProfId, setSelectedProfId] = useState<string>(professionals[0]?.public_id ?? "");
  const [schedules, setSchedules] = useState<ProfessionalScheduleItem[]>([]);
  const [timeOffs, setTimeOffs] = useState<ProfessionalTimeOffItem[]>([]);

  // Schedule form
  const [dayOfWeek, setDayOfWeek] = useState(1);
  const [startTime, setStartTime] = useState("09:00");
  const [endTime, setEndTime] = useState("13:00");

  // Time-off form
  const todayIso = toIsoDate(new Date());
  const [toAllDay, setToAllDay] = useState(false);
  const [toStartDate, setToStartDate] = useState(addDays(todayIso, 1));
  const [toEndDate, setToEndDate] = useState(addDays(todayIso, 1));
  const [toStartTime, setToStartTime] = useState("10:00");
  const [toEndTime, setToEndTime] = useState("12:00");
  const [toReason, setToReason] = useState("");

  // Centralized calendar
  const [weekStart, setWeekStart] = useState(todayIso);
  const [calendarProfFilter, setCalendarProfFilter] = useState("");
  const [calendar, setCalendar] = useState<ClinicCalendarResponse | null>(null);
  const [calendarLoading, setCalendarLoading] = useState(false);

  useEffect(() => {
    if (!selectedProfId && professionals.length > 0) {
      setSelectedProfId(professionals[0].public_id);
    }
  }, [professionals, selectedProfId]);

  const loadProfScheduling = useCallback(
    async (profId: string) => {
      if (!profId) return;
      try {
        const [scheds, tos] = await Promise.all([
          listProfessionalSchedules(orgPublicId, profId),
          listProfessionalTimeOffs(orgPublicId, profId)
        ]);
        setSchedules(scheds);
        setTimeOffs(tos);
      } catch (err) {
        onFeedback({
          type: "err",
          text: err instanceof ApiClientError ? err.message : "Error cargando agenda del profesional."
        });
      }
    },
    [orgPublicId, onFeedback]
  );

  const loadCalendar = useCallback(async () => {
    setCalendarLoading(true);
    try {
      const data = await getClinicCalendar(orgPublicId, {
        start_date: weekStart,
        end_date: addDays(weekStart, 6),
        professional_public_id: calendarProfFilter || undefined
      });
      setCalendar(data);
    } catch (err) {
      onFeedback({
        type: "err",
        text: err instanceof ApiClientError ? err.message : "Error cargando calendario centralizado."
      });
    } finally {
      setCalendarLoading(false);
    }
  }, [orgPublicId, weekStart, calendarProfFilter, onFeedback]);

  useEffect(() => {
    if (selectedProfId) {
      void loadProfScheduling(selectedProfId);
    }
  }, [selectedProfId, loadProfScheduling]);

  useEffect(() => {
    void loadCalendar();
  }, [loadCalendar]);

  async function handleCreateSchedule(e: FormEvent) {
    e.preventDefault();
    if (!selectedProfId) return;
    try {
      const created = await createProfessionalSchedule(orgPublicId, selectedProfId, {
        day_of_week: dayOfWeek,
        start_time: startTime,
        end_time: endTime,
        split_overnight: true
      });
      await Promise.all([loadProfScheduling(selectedProfId), loadCalendar()]);
      onFeedback({
        type: "ok",
        text:
          created.length > 1
            ? "Horario nocturno dividido y guardado en dos días consecutivos."
            : "Franja horaria agregada."
      });
    } catch (err) {
      onFeedback({
        type: "err",
        text: err instanceof ApiClientError ? err.formatDetails() : "No se pudo guardar el horario."
      });
    }
  }

  async function handleCreateTimeOff(e: FormEvent) {
    e.preventDefault();
    if (!selectedProfId) return;
    try {
      await createProfessionalTimeOff(orgPublicId, selectedProfId, {
        start_date: toStartDate,
        end_date: toEndDate,
        start_time: toAllDay ? undefined : toStartTime,
        end_time: toAllDay ? undefined : toEndTime,
        all_day: toAllDay,
        reason: toReason.trim() || undefined
      });
      setToReason("");
      await Promise.all([loadProfScheduling(selectedProfId), loadCalendar()]);
      onFeedback({ type: "ok", text: "Bloqueo / ausencia registrado correctamente." });
    } catch (err) {
      onFeedback({
        type: "err",
        text: err instanceof ApiClientError ? err.formatDetails() : "No se pudo registrar la ausencia."
      });
    }
  }

  if (professionals.length === 0) {
    return (
      <div className="rounded-xl border border-amber-200 bg-amber-50 p-5 text-sm text-amber-900">
        Cargá al menos un profesional en la pestaña &ldquo;Profesionales y Servicios (Fase 3)&rdquo; para gestionar agendas.
      </div>
    );
  }

  return (
    <div className="space-y-6">
      <div className="rounded-xl border border-sky-200 bg-sky-50 px-4 py-3 text-xs text-sky-900">
        Configuración activa de la clínica: <strong>{clinic.timezone}</strong> · Intervalo de turnos:{" "}
        <strong>{clinic.slot_interval_minutes} min</strong> · Horizonte público:{" "}
        <strong>{clinic.availability_horizon_days} días</strong> (editable en la pestaña Clínica).
      </div>

      <div className="grid gap-6 lg:grid-cols-2">
        <section className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="text-lg font-semibold text-slate-900">Horarios semanales por profesional</h2>
            <select
              aria-label="Seleccionar profesional para agenda"
              value={selectedProfId}
              onChange={(e) => setSelectedProfId(e.target.value)}
              className="rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-sm"
            >
              {professionals.map((p) => (
                <option key={p.public_id} value={p.public_id}>
                  {p.full_name}
                </option>
              ))}
            </select>
          </div>

          {canMutate ? (
            <form onSubmit={handleCreateSchedule} className="space-y-3 rounded-lg bg-slate-50 p-4">
              <div className="grid grid-cols-3 gap-2">
                <div>
                  <label htmlFor="sched-day" className="block text-xs text-slate-600">
                    Día
                  </label>
                  <select
                    id="sched-day"
                    value={dayOfWeek}
                    onChange={(e) => setDayOfWeek(Number(e.target.value))}
                    className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-2 py-1.5 text-sm"
                  >
                    {DAY_NAMES.map((name, idx) => (
                      <option key={name} value={idx}>
                        {name}
                      </option>
                    ))}
                  </select>
                </div>
                <div>
                  <label htmlFor="sched-start" className="block text-xs text-slate-600">
                    Desde
                  </label>
                  <input
                    id="sched-start"
                    type="time"
                    required
                    value={startTime}
                    onChange={(e) => setStartTime(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-2 py-1.5 text-sm"
                  />
                </div>
                <div>
                  <label htmlFor="sched-end" className="block text-xs text-slate-600">
                    Hasta
                  </label>
                  <input
                    id="sched-end"
                    type="time"
                    required
                    value={endTime}
                    onChange={(e) => setEndTime(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-2 py-1.5 text-sm"
                  />
                </div>
              </div>
              <p className="text-[11px] text-slate-500">
                Si &ldquo;Hasta&rdquo; es menor a &ldquo;Desde&rdquo; (turno nocturno), se divide automáticamente en dos días consecutivos.
              </p>
              <button
                type="submit"
                className="rounded-lg bg-sky-700 px-3 py-1.5 text-xs font-medium text-white hover:bg-sky-800"
              >
                Agregar franja horaria
              </button>
            </form>
          ) : (
            <p className="text-xs text-amber-800">La organización debe estar aprobada para modificar agendas.</p>
          )}

          <ul className="divide-y divide-slate-200 text-sm">
            {schedules.length === 0 ? (
              <li className="py-3 text-slate-500">Este profesional aún no tiene franjas cargadas.</li>
            ) : (
              schedules.map((s) => (
                <li key={s.public_id} className="flex items-center justify-between gap-2 py-2.5">
                  <div>
                    <span className="font-medium text-slate-900">{DAY_NAMES[s.day_of_week]}</span>{" "}
                    <span className="font-mono text-xs text-slate-700">
                      {s.start_time} – {s.end_time}
                    </span>
                    {!s.active && <span className="ml-2 text-xs text-slate-400">(Inactivo)</span>}
                  </div>
                  {canMutate && (
                    <div className="flex gap-2">
                      <button
                        type="button"
                        onClick={async () => {
                          try {
                            await updateProfessionalSchedule(orgPublicId, selectedProfId, s.public_id, {
                              active: !s.active
                            });
                            await Promise.all([loadProfScheduling(selectedProfId), loadCalendar()]);
                            onFeedback({
                              type: "ok",
                              text: s.active ? "Franja pausada." : "Franja reactivada."
                            });
                          } catch (err) {
                            onFeedback({
                              type: "err",
                              text: err instanceof ApiClientError ? err.formatDetails() : "No se pudo actualizar la franja."
                            });
                          }
                        }}
                        className="rounded border border-slate-300 px-2 py-1 text-xs text-slate-700"
                      >
                        {s.active ? "Pausar" : "Activar"}
                      </button>
                      <button
                        type="button"
                        onClick={async () => {
                          try {
                            await deleteProfessionalSchedule(orgPublicId, selectedProfId, s.public_id);
                            await Promise.all([loadProfScheduling(selectedProfId), loadCalendar()]);
                            onFeedback({ type: "ok", text: "Franja eliminada." });
                          } catch (err) {
                            onFeedback({
                              type: "err",
                              text: err instanceof ApiClientError ? err.message : "No se pudo eliminar la franja."
                            });
                          }
                        }}
                        className="rounded border border-rose-200 px-2 py-1 text-xs text-rose-700"
                      >
                        Eliminar
                      </button>
                    </div>
                  )}
                </li>
              ))
            )}
          </ul>
        </section>

        <section className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm space-y-4">
          <h2 className="text-lg font-semibold text-slate-900">Bloqueos y ausencias</h2>

          {canMutate && (
            <form onSubmit={handleCreateTimeOff} className="space-y-3 rounded-lg bg-slate-50 p-4">
              <label className="inline-flex items-center gap-2 text-xs font-medium text-slate-700">
                <input
                  type="checkbox"
                  checked={toAllDay}
                  onChange={(e) => setToAllDay(e.target.checked)}
                />
                Día completo o múltiples días
              </label>

              <div className="grid grid-cols-2 gap-2">
                <div>
                  <label htmlFor="to-start-date" className="block text-xs text-slate-600">
                    Fecha inicio
                  </label>
                  <input
                    id="to-start-date"
                    type="date"
                    required
                    value={toStartDate}
                    onChange={(e) => {
                      setToStartDate(e.target.value);
                      if (e.target.value > toEndDate) setToEndDate(e.target.value);
                    }}
                    className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-2 py-1.5 text-sm"
                  />
                </div>
                <div>
                  <label htmlFor="to-end-date" className="block text-xs text-slate-600">
                    Fecha fin
                  </label>
                  <input
                    id="to-end-date"
                    type="date"
                    required
                    min={toStartDate}
                    value={toEndDate}
                    onChange={(e) => setToEndDate(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-2 py-1.5 text-sm"
                  />
                </div>
              </div>

              {!toAllDay && (
                <div className="grid grid-cols-2 gap-2">
                  <div>
                    <label htmlFor="to-start-time" className="block text-xs text-slate-600">
                      Hora inicio
                    </label>
                    <input
                      id="to-start-time"
                      type="time"
                      required
                      value={toStartTime}
                      onChange={(e) => setToStartTime(e.target.value)}
                      className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-2 py-1.5 text-sm"
                    />
                  </div>
                  <div>
                    <label htmlFor="to-end-time" className="block text-xs text-slate-600">
                      Hora fin
                    </label>
                    <input
                      id="to-end-time"
                      type="time"
                      required
                      value={toEndTime}
                      onChange={(e) => setToEndTime(e.target.value)}
                      className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-2 py-1.5 text-sm"
                    />
                  </div>
                </div>
              )}

              <div>
                <label htmlFor="to-reason" className="block text-xs text-slate-600">
                  Motivo interno (opcional — nunca visible al público)
                </label>
                <input
                  id="to-reason"
                  maxLength={160}
                  placeholder="Ej. Congreso anual / Vacaciones"
                  value={toReason}
                  onChange={(e) => setToReason(e.target.value)}
                  className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-sm"
                />
              </div>

              <button
                type="submit"
                className="rounded-lg bg-slate-900 px-3 py-1.5 text-xs font-medium text-white hover:bg-slate-800"
              >
                Registrar ausencia
              </button>
            </form>
          )}

          <ul className="divide-y divide-slate-200 text-sm">
            {timeOffs.length === 0 ? (
              <li className="py-3 text-slate-500">Sin ausencias programadas para este profesional.</li>
            ) : (
              timeOffs.map((to) => (
                <li key={to.public_id} className="flex items-center justify-between gap-2 py-2.5">
                  <div>
                    <p className="text-xs font-medium text-slate-800">
                      {formatInstantInClinicTimezone(to.starts_at, clinic.timezone, "es-AR")} →{" "}
                      {formatInstantInClinicTimezone(to.ends_at, clinic.timezone, "es-AR")}
                    </p>
                    {to.reason && <p className="text-xs text-slate-500">Motivo interno: {to.reason}</p>}
                  </div>
                  {canMutate && (
                    <button
                      type="button"
                      onClick={async () => {
                        try {
                          await deleteProfessionalTimeOff(orgPublicId, selectedProfId, to.public_id);
                          await Promise.all([loadProfScheduling(selectedProfId), loadCalendar()]);
                          onFeedback({ type: "ok", text: "Ausencia eliminada." });
                        } catch (err) {
                          onFeedback({
                            type: "err",
                            text: err instanceof ApiClientError ? err.message : "No se pudo eliminar la ausencia."
                          });
                        }
                      }}
                      className="rounded border border-rose-200 px-2 py-1 text-xs text-rose-700"
                    >
                      Eliminar
                    </button>
                  )}
                </li>
              ))
            )}
          </ul>
        </section>
      </div>

      <section className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-lg font-semibold text-slate-900">Calendario centralizado de la clínica</h2>
            <p className="text-xs text-slate-500">
              Semana del {weekStart} al {addDays(weekStart, 6)} ({clinic.timezone})
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <select
              aria-label="Filtrar calendario por profesional"
              value={calendarProfFilter}
              onChange={(e) => setCalendarProfFilter(e.target.value)}
              className="rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs"
            >
              <option value="">Todos los profesionales</option>
              {professionals
                .filter((p) => p.active)
                .map((p) => (
                  <option key={p.public_id} value={p.public_id}>
                    {p.full_name}
                  </option>
                ))}
            </select>
            <button
              type="button"
              onClick={() => setWeekStart(addDays(weekStart, -7))}
              className="rounded-lg border border-slate-300 px-2.5 py-1.5 text-xs text-slate-700 hover:bg-slate-100"
            >
              ← Anterior
            </button>
            <button
              type="button"
              onClick={() => setWeekStart(todayIso)}
              className="rounded-lg border border-slate-300 px-2.5 py-1.5 text-xs text-slate-700 hover:bg-slate-100"
            >
              Hoy
            </button>
            <button
              type="button"
              onClick={() => setWeekStart(addDays(weekStart, 7))}
              className="rounded-lg border border-slate-300 px-2.5 py-1.5 text-xs text-slate-700 hover:bg-slate-100"
            >
              Siguiente →
            </button>
          </div>
        </div>

        {calendarLoading ? (
          <p className="text-sm text-slate-500">Cargando calendario...</p>
        ) : !calendar ? null : (
          <div className="grid gap-3 md:grid-cols-7">
            {calendar.days.map((day) => (
              <div key={day.date} className="rounded-lg border border-slate-200 bg-slate-50 p-3 space-y-2">
                <div className="border-b border-slate-200 pb-1">
                  <p className="text-xs font-semibold text-slate-900">{DAY_NAMES[day.day_of_week]}</p>
                  <p className="font-mono text-[11px] text-slate-500">{day.date}</p>
                </div>

                {day.working_blocks.length === 0 && day.time_offs.length === 0 ? (
                  <p className="text-[11px] text-slate-400">Sin atención</p>
                ) : (
                  <div className="space-y-1.5">
                    {day.working_blocks.map((wb) => (
                      <div
                        key={`${wb.schedule_public_id}-${day.date}`}
                        className="rounded bg-sky-100 px-2 py-1 text-[11px] text-sky-900"
                      >
                        <p className="font-semibold">{wb.professional_name}</p>
                        <p className="font-mono">
                          {wb.start_time}–{wb.end_time}
                        </p>
                      </div>
                    ))}
                    {day.time_offs.map((to) => (
                      <div
                        key={`${to.public_id}-${day.date}`}
                        className="rounded border border-amber-300 bg-amber-50 px-2 py-1 text-[11px] text-amber-900"
                      >
                        <p className="font-semibold">Ausencia: {to.professional_name}</p>
                        {to.reason && <p className="truncate text-[10px]">{to.reason}</p>}
                      </div>
                    ))}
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
