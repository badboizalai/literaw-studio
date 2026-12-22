// Tìm không dấu dùng chung (bảng phím tắt U01, hướng dẫn U06): NFD, bỏ dấu kết hợp, đ→d, chữ thường.
export const fold = (s: string): string =>
  s.normalize("NFD").replace(/\p{M}/gu, "").replace(/[đĐ]/g, "d").toLowerCase();
