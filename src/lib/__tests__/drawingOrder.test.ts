import { describe, expect, it } from "vitest";
import { sortForDrawing, type OrderableCategory } from "../drawingOrder";

const cat = (
  nama_nomor_tanding: string,
  is_kumite = true,
  is_beregu = false
): OrderableCategory => ({ nama_nomor_tanding, is_kumite, is_beregu });

describe("sortForDrawing", () => {
  it("groups age aliases into canonical tiers so PRA USIA DINI / KADET / U21 align cleanly", () => {
    const input = [
      cat("KUMITE SENIOR PUTRA -60 KG"),
      cat("KUMITE UNDER 21 PUTRA -60 KG"),
      cat("KUMITE JUNIOR PUTRA -60 KG"),
      cat("KUMITE CADET PUTRA -52 KG"),
      cat("KUMITE KADET PUTRA -57 KG"),
      cat("KUMITE U-21 PUTRA -67 KG"),
      cat("KUMITE U21 PUTRA -75 KG"),
      cat("KUMITE PRA-USIA DINI PUTRA -25 KG"),
      cat("KUMITE PRA USIA DINI PUTRA -20 KG"),
      cat("KUMITE USIA DINI PUTRA -25 KG"),
    ];

    expect(sortForDrawing(input).map((c) => c.nama_nomor_tanding)).toEqual([
      "KUMITE PRA USIA DINI PUTRA -20 KG",
      "KUMITE PRA-USIA DINI PUTRA -25 KG",
      "KUMITE USIA DINI PUTRA -25 KG",
      "KUMITE CADET PUTRA -52 KG",
      "KUMITE KADET PUTRA -57 KG",
      "KUMITE JUNIOR PUTRA -60 KG",
      "KUMITE UNDER 21 PUTRA -60 KG",
      "KUMITE U-21 PUTRA -67 KG",
      "KUMITE U21 PUTRA -75 KG",
      "KUMITE SENIOR PUTRA -60 KG",
    ]);
  });

  it("orders PA/PUTRA/MALE before PI/PUTRI/FEMALE within the same age tier", () => {
    const input = [
      cat("KUMITE SENIOR PI -55 KG"),
      cat("KUMITE SENIOR PUTRI -50 KG"),
      cat("KUMITE SENIOR PA -67 KG"),
      cat("KUMITE SENIOR PUTRA -60 KG"),
    ];

    expect(sortForDrawing(input).map((c) => c.nama_nomor_tanding)).toEqual([
      "KUMITE SENIOR PUTRA -60 KG",
      "KUMITE SENIOR PA -67 KG",
      "KUMITE SENIOR PUTRI -50 KG",
      "KUMITE SENIOR PI -55 KG",
    ]);
  });

  it("sorts weights lighter first with -84 before +84 before OPEN", () => {
    const input = [
      cat("KUMITE SENIOR PUTRA OPEN"),
      cat("KUMITE SENIOR PUTRA +84 KG"),
      cat("KUMITE SENIOR PUTRA -84 KG"),
      cat("KUMITE SENIOR PUTRA -60 KG"),
    ];

    expect(sortForDrawing(input).map((c) => c.nama_nomor_tanding)).toEqual([
      "KUMITE SENIOR PUTRA -60 KG",
      "KUMITE SENIOR PUTRA -84 KG",
      "KUMITE SENIOR PUTRA +84 KG",
      "KUMITE SENIOR PUTRA OPEN",
    ]);
  });
});
