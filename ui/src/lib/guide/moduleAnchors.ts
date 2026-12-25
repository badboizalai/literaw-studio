export type GuideRef = `${string}#${string}`;
export const HOME_ANCHOR = "00-gioi-thieu#ve-app";
export const moduleAnchors = {
  library: "02-thu-vien-va-chon-anh#thu-vien",
  edit: "03-chinh-sua-co-ban#che-do-su-dung",
  retouch: "06-retouch-da#lam-min-da",
  effects: "08-hieu-ung-anh-sang-film#hieu-ung",
  export: "10-xu-ly-hang-loat-va-xuat-anh#xuat-anh",
} as const satisfies Record<string, GuideRef>;
