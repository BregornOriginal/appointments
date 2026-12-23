import { describe, expect, test } from "vitest";
import { accountTypesFor } from "../accountCreationAuthorization";

describe("account creation selector", () => {
  test("renders the approved production policy", () => {
    expect(accountTypesFor("global-admin")).toEqual(["clinic-owner"]);
    expect(accountTypesFor("clinic-owner")).toEqual(["professional", "secretary"]);
    expect(accountTypesFor("professional")).toEqual([]);
    expect(accountTypesFor("secretary")).toEqual([]);
    expect(accountTypesFor("patient")).toEqual([]);
  });
});
