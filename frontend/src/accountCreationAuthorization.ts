export type AccountActor =
  "global-admin" | "clinic-owner" | "professional" | "secretary" | "patient";
export type AccountType = "clinic-owner" | "professional" | "secretary";

export function accountTypesFor(actor: AccountActor): AccountType[] {
  if (actor === "global-admin") return ["clinic-owner"];
  if (actor === "clinic-owner") return ["professional", "secretary"];
  return [];
}
