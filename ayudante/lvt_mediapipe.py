"""Ayudante de LiveVT2d: rastrea la cara con MediaPipe y envía medidas por UDP.

No envía imágenes. Cada cuadro es una línea de texto:
LVT1 yaw pitch roll ojo_der ojo_izq mirada_x mirada_y boca ancho sonrisa ceja_der ceja_izq
ancho_imagen alto_imagen x0 y0 … x67 y67
Pulsa Q en la ventana de la cámara (o cierra la consola) para salir.
"""
import argparse
import math
import os
import socket
import sys
import time


def resource(name):
    """Archivo incluido junto al script o dentro del ejecutable."""
    base = getattr(sys, "_MEIPASS", os.path.dirname(os.path.abspath(__file__)))
    return os.path.join(base, name)


def measure(points, shapes):
    """points: 478 puntos (x, y) en píxeles. shapes: {nombre: 0..1}."""
    def mean(*ids):
        return (sum(points[i][0] for i in ids) / len(ids), sum(points[i][1] for i in ids) / len(ids))

    def sub(a, b):
        return (a[0] - b[0], a[1] - b[1])

    def dot(a, b):
        return a[0] * b[0] + a[1] * b[1]

    # "Derecho" es el ojo derecho de la persona: a la izquierda de la imagen.
    right, left = mean(33, 133), mean(362, 263)
    between = sub(left, right)
    apart = math.hypot(*between)
    half_face = math.hypot(*sub(points[454], points[234])) / 2
    if apart < 1 or half_face < 1:
        return None
    across = (between[0] / apart, between[1] / apart)
    down = (-across[1], across[0])
    nose = points[1]
    yaw = dot(sub(nose, mean(234, 454)), across) / half_face
    pitch = dot(sub(nose, mean(33, 133, 362, 263)), down) / apart
    roll = math.atan2(across[1], across[0])

    def b(name):
        return shapes.get(name, 0.0)

    gaze_x = gaze_y = 0.0
    eyes = 0
    for iris, center, a, c, blink in ((468, right, 33, 133, "eyeBlinkRight"), (473, left, 362, 263, "eyeBlinkLeft")):
        half = math.hypot(*sub(points[c], points[a])) / 2
        if b(blink) < 0.6 and half > 0.5:
            d = sub(points[iris], center)
            gaze_x += dot(d, across) / half
            gaze_y += dot(d, down) / half
            eyes += 1
    if eyes:
        gaze_x, gaze_y = gaze_x / eyes, gaze_y / eyes

    smile = (b("mouthSmileLeft") + b("mouthSmileRight")) / 2
    frown = (b("mouthFrownLeft") + b("mouthFrownRight")) / 2
    stretch = (b("mouthStretchLeft") + b("mouthStretchRight")) / 2
    round_ = max(b("mouthPucker"), b("mouthFunnel"))

    def brow(side):
        up = max(b("browInnerUp"), b("browOuterUp" + side))
        return 0.33 + 0.07 * (up - b("browDown" + side))

    # Las medidas van en las mismas unidades que las de OpenSeeFace.
    return (
        yaw,
        pitch,
        roll,
        1.0 - b("eyeBlinkRight"),
        1.0 - b("eyeBlinkLeft"),
        gaze_x,
        gaze_y,
        0.45 * b("jawOpen"),
        0.8 + 0.15 * max(smile, stretch) - 0.25 * round_,
        0.08 * (smile - frown),
        brow("Right"),
        brow("Left"),
    )


# Puntos de MediaPipe equivalentes a los 66 de OpenSeeFace, más las dos pupilas.
OUTLINE = (
    162, 234, 93, 58, 172, 136, 149, 148, 152, 377, 378, 365, 397, 288, 323, 454, 389,
    71, 63, 105, 66, 107, 336, 296, 334, 293, 301,
    168, 197, 5, 4, 75, 97, 2, 326, 305,
    33, 160, 158, 133, 153, 144, 362, 385, 387, 263, 373, 380,
    39, 37, 0, 267, 269, 405, 314, 17, 84, 181,
    61, 82, 13, 312, 291, 317, 14, 87,
    468, 473,
)


def line(values, size=None, points=None):
    text = "LVT1 " + " ".join(f"{v:.5f}" for v in values)
    if points:
        text += f" {size[0]} {size[1]} " + " ".join(f"{points[i][0]:.1f} {points[i][1]:.1f}" for i in OUTLINE)
    return text.encode("ascii")


# Número de versión del ayudante: súbelo cuando cambie y vuelve a ejecutar el flujo «Ayudante MediaPipe».
HELPER_VERSION = "1.1.0"


def body_line(marks, width, height):
    """Brazos para LiveVT2d: primero el que sale a la izquierda de la imagen (el derecho de la persona)."""
    out = []
    for ids in ((12, 14, 16), (11, 13, 15)):
        seen = min(marks[i].visibility for i in ids) > 0.5
        for i in ids:
            out.append(f"{marks[i].x * width:.1f} {marks[i].y * height:.1f}")
        out.append("1" if seen else "0")
    return ("LVB1 " + " ".join(out)).encode("ascii")


def main():
    parser = argparse.ArgumentParser(description="Rastreo facial con MediaPipe para LiveVT2d")
    parser.add_argument("--camera", type=int, default=0, help="número de cámara")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=11574)
    parser.add_argument("--model", default=resource("face_landmarker.task"))
    parser.add_argument("--no-window", action="store_true", help="no mostrar la cámara")
    parser.add_argument("--width", type=int, default=640, help="ancho que pedir a la cámara")
    parser.add_argument("--height", type=int, default=480, help="alto que pedir a la cámara")
    parser.add_argument("--fps", type=int, default=30, help="cuadros por segundo que pedir a la cámara")
    parser.add_argument("--version", action="version", version=HELPER_VERSION)
    parser.add_argument("--body", action="store_true", help="envía también los brazos (necesita pose_landmarker.task)")
    parser.add_argument("--pose-model", default=resource("pose_landmarker.task"))
    parser.add_argument("--list-cameras", action="store_true", help="escribe «número: nombre» de cada cámara y termina")
    args = parser.parse_args()

    if args.list_cameras:
        # El orden de DirectShow es el mismo que usa OpenCV con CAP_DSHOW.
        try:
            from pygrabber.dshow_graph import FilterGraph
            for number, name in enumerate(FilterGraph().get_input_devices()):
                print(f"{number}: {name}")
        except Exception as error:  # sin pygrabber o fuera de Windows: lista vacía
            print(f"No se pudo listar las cámaras: {error}", file=sys.stderr)
        return

    # Se importan aquí para que --help responda al instante.
    import cv2
    import mediapipe as mp
    from mediapipe.tasks.python import BaseOptions, vision

    if not os.path.isfile(args.model):
        sys.exit(f"Falta el modelo: {args.model}")
    with open(args.model, "rb") as file:
        model = file.read()
    options = vision.FaceLandmarkerOptions(
        base_options=BaseOptions(model_asset_buffer=model),
        running_mode=vision.RunningMode.VIDEO,
        num_faces=1,
        output_face_blendshapes=True,
    )
    pose = None
    if args.body:
        if os.path.isfile(args.pose_model):
            with open(args.pose_model, "rb") as file:
                pose_options = vision.PoseLandmarkerOptions(
                    base_options=BaseOptions(model_asset_buffer=file.read()),
                    running_mode=vision.RunningMode.VIDEO,
                    num_poses=1,
                )
            pose = vision.PoseLandmarker.create_from_options(pose_options)
        else:
            print(f"Falta el modelo del cuerpo ({args.pose_model}); se sigue solo con la cara.")
    backend = cv2.CAP_DSHOW if os.name == "nt" else cv2.CAP_ANY
    camera = cv2.VideoCapture(args.camera, backend)
    if not camera.isOpened():
        sys.exit(f"No se pudo abrir la cámara {args.camera}. Prueba con otro número.")
    # Sin MJPG muchas cámaras bajan a unos 5 cuadros por segundo.
    camera.set(cv2.CAP_PROP_FOURCC, cv2.VideoWriter_fourcc(*"MJPG"))
    camera.set(cv2.CAP_PROP_FRAME_WIDTH, args.width)
    camera.set(cv2.CAP_PROP_FRAME_HEIGHT, args.height)
    camera.set(cv2.CAP_PROP_FPS, args.fps)
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    start = time.monotonic()
    last = -1
    print(f"Enviando a {args.host}:{args.port}.")
    with vision.FaceLandmarker.create_from_options(options) as tracker:
        while True:
            ok, frame = camera.read()
            if not ok:
                sys.exit("La cámara dejó de enviar imagen.")
            stamp = max(last + 1, int((time.monotonic() - start) * 1000))
            last = stamp
            image = mp.Image(image_format=mp.ImageFormat.SRGB, data=cv2.cvtColor(frame, cv2.COLOR_BGR2RGB))
            result = tracker.detect_for_video(image, stamp)
            if pose is not None:
                found = pose.detect_for_video(image, stamp)
                if found.pose_landmarks:
                    sock.sendto(body_line(found.pose_landmarks[0], frame.shape[1], frame.shape[0]), (args.host, args.port))
            if result.face_landmarks and result.face_blendshapes:
                height, width = frame.shape[:2]
                points = [(p.x * width, p.y * height) for p in result.face_landmarks[0]]
                shapes = {c.category_name: c.score for c in result.face_blendshapes[0]}
                values = measure(points, shapes)
                if values:
                    sock.sendto(line(values, (width, height), points), (args.host, args.port))
                if not args.no_window:
                    for x, y in points[::4]:
                        cv2.circle(frame, (int(x), int(y)), 1, (0, 255, 0), -1)
            if not args.no_window:
                # Solo la vista previa va en espejo.
                cv2.imshow("LiveVT2d - MediaPipe", cv2.flip(frame, 1))
                if cv2.waitKey(1) & 0xFF == ord("q"):
                    break
    if pose is not None:
        pose.close()
    camera.release()
    cv2.destroyAllWindows()


if __name__ == "__main__":
    # LiveVT2d guarda estos mensajes para mostrarlos si algo falla.
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")
    try:
        main()
    except SystemExit as error:
        if isinstance(error.code, str):
            print(error.code)
            # Deja leer el mensaje si se abrió con doble clic.
            time.sleep(8)
        raise
