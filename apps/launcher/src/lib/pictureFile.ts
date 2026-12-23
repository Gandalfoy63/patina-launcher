/** Side of a profile picture, in pixels. */
const SIDE = 256;
const JPEG_QUALITY = 0.9;

/** The middle square of a picture file, made small, as base64 JPEG. Fails when it is not a picture. */
export async function toAvatar(file: File): Promise<string> {
  const image = await createImageBitmap(file);
  const side = Math.min(image.width, image.height);
  const canvas = document.createElement("canvas");
  canvas.width = SIDE;
  canvas.height = SIDE;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("no canvas");
  context.imageSmoothingQuality = "high";
  // JPEG has no transparency: what is see-through takes the page's colour.
  context.fillStyle = getComputedStyle(document.body).backgroundColor;
  context.fillRect(0, 0, SIDE, SIDE);
  const left = (image.width - side) / 2;
  const top = (image.height - side) / 2;
  context.drawImage(image, left, top, side, side, 0, 0, SIDE, SIDE);
  image.close();
  return canvas.toDataURL("image/jpeg", JPEG_QUALITY).split(",")[1] ?? "";
}
