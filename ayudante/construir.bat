@echo off
rem Crea dist\LiveVT2d-mediapipe\LiveVT2d-mediapipe.exe. Requiere Python 3.10 a 3.12 (python.org).
cd /d "%~dp0"
py -3.12 -m venv .venv 2>nul || py -3.11 -m venv .venv 2>nul || py -3.10 -m venv .venv
if not exist .venv\Scripts\python.exe goto sin_python
.venv\Scripts\python -m pip install --upgrade pip || goto error
.venv\Scripts\python -m pip install -r requisitos.txt || goto error
if not exist face_landmarker.task curl -fL -o face_landmarker.task https://storage.googleapis.com/mediapipe-models/face_landmarker/face_landmarker/float16/latest/face_landmarker.task
if not exist face_landmarker.task curl -fL -o face_landmarker.task https://huggingface.co/litert-community/MediaPipe-FaceLandmarker/resolve/main/face_landmarker.task
if not exist face_landmarker.task goto error
if not exist pose_landmarker.task curl -fL -o pose_landmarker.task https://storage.googleapis.com/mediapipe-models/pose_landmarker/pose_landmarker_lite/float16/latest/pose_landmarker_lite.task
if not exist pose_landmarker.task echo Sin pose_landmarker.task: el seguimiento de brazos no funcionara.
set POSE=
if exist pose_landmarker.task set POSE=--add-data "pose_landmarker.task;."
.venv\Scripts\pyinstaller --noconfirm --onedir --name LiveVT2d-mediapipe --collect-all mediapipe --add-data "face_landmarker.task;." %POSE% lvt_mediapipe.py || goto error
rem La carpeta build tiene un .exe incompleto que no funciona: se borra para no elegirlo por error.
if exist build rmdir /s /q build
echo.
echo Listo: %~dp0dist\LiveVT2d-mediapipe\LiveVT2d-mediapipe.exe
explorer "%~dp0dist\LiveVT2d-mediapipe"
pause
exit /b 0
:sin_python
echo No se encontro Python 3.10, 3.11 o 3.12. Instalalo desde https://www.python.org/downloads/
pause
exit /b 1
:error
echo.
echo Algo fallo. Copia el texto de arriba para revisarlo.
pause
exit /b 1
