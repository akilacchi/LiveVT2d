# LiveVT2d — versión 0.21.3

## Compilar (Windows)
En esta carpeta:

    cargo run --release

La primera vez descarga las librerías. El ejecutable queda en `target\release\LiveVT2d.exe`.
Las pruebas de la lógica se corren con `cargo test`.

## Novedades de la 0.21.3
- **Cuello y torso se doblan con la cabeza**: el borde de arriba del cuello sigue a la cabeza por completo y el de abajo se queda en su sitio (antes giraba solo un 35 % entero).
- **Idiomas**: unos 380 textos traducidos (descripciones, partes del cuerpo, huesos, calibración…). Se incluyen fuentes Noto Sans CJK recortadas (japonés, chino y coreano, licencia OFL, carpeta `assets/fonts`); la lista de idiomas muestra también el nombre en inglés. Los avisos con datos variables siguen en español.
- **MediaPipe con número de versión**: el ayudante lleva ahora su versión (`--version`, `version.txt` en el paquete y en el release). Ayuda > «Buscar actualización de MediaPipe» / «Actualizar MediaPipe a …», y aviso al abrir el programa si hay una nueva. Hay que volver a ejecutar el flujo «Ayudante MediaPipe» en GitHub Actions para publicar la 1.1.0 (con soporte de brazos).

## Novedades de la 0.21.2
- **Idiomas** (Opciones > Idioma): español, inglés, japonés, chino, coreano, portugués y francés. Se traducen menús, pestañas, botones y textos de las pantallas (unos 200); los avisos que cambian según la situación siguen en español por ahora. Para japonés, chino y coreano se carga una fuente del sistema (Windows: Yu Gothic, Meiryo, Microsoft YaHei, Malgun Gothic). Las traducciones están en `src/idiomas.tsv`: puedes corregirlas o añadir líneas.
- **Variaciones**: bajo «Estado» hay una fila «Variación» para elegir la variación de la capa (o «Base»), con botón «Abrir»; si la capa no está preparada, aparece «Preparar para variaciones», que te lleva a la pestaña Variaciones. «Tipo de gesto» solo muestra los gestos de la parte elegida (boca, cejas…).
- **Pelo en ángulos extremos**: topes más estrictos (giro por eslabón 35°, distancia al sitio 40 %, más amortiguación en el modelo base).

## Novedades de la 0.21.1 (versión de prueba del pelo)
- **Físicas reiniciadas al cambiar de pose**: al pasar de frente a 3/4 o 1/4 (y al volver) las cuerdas y cadenas se reinician en su sitio, sin movimiento acumulado. Si con esto el pelo ya no sale lanzado, el fallo venía de la física en el cambio de pose.
- **Variaciones → capa nueva**: la copia ya no se desplaza 20 px (el error venía de duplicar). Queda exactamente como se ve en el editor, la capa original vuelve a verse como base y la copia queda seleccionada.
- **Expresión facial**: en el paso 2 elige el *tipo de gesto* (boca abierta/cerrada, A E I O U, sonrisa, tristeza, cejas arriba/abajo): con el rastreo se activa sola. También puedes «Crear expresión con este nombre» o **guardar la variación en una expresión ya creada** (reemplaza la de la misma capa en esa expresión). Ya no se crea una expresión automática al elegir «Expresión facial».

## Novedades de la 0.21.0
- **Pelo y cuerdas más seguros**: la velocidad de cada punto, lo que se aleja de su sitio y el giro de cada eslabón tienen tope, para que un salto del rastreo no lance el flequillo o los mechones. (No he podido reproducir el fallo exacto; si persiste, dime en qué postura ocurre.)
- **Parámetros con interpolación**: en Variaciones, «Parámetro del rastreo». Las fases de un elemento (base + variaciones «Por fases») se reparten de 0 a 1 en una medida (cierre de ojo, boca, sonrisa, cejas, giro, cabeceo, inclinación) y se mezclan las vecinas. Una expresión activa que elige otra variación manda sobre el parámetro.
- **Seguimiento de brazos y manos** (MediaPipe): activa «Seguir también brazos y manos» en Rastreo y reinicia el rastreador. Las capas con rol Brazo giran sobre su pivote (el hombro) y las de rol Mano sobre su muñeca. Dibuja los brazos colgando hacia abajo. Necesita `pose_landmarker.task` junto al ayudante (`construir.bat` lo descarga).
- Proyecto formato 15.

## Novedades de la 0.20.2
- Físicas con varios anclajes: cada punto mezcla suavemente las cuerdas cercanas y ya no salta de una a otra (la malla se
  rasgaba en picos al girar o inclinar mucho la cabeza); además hay un tope al desplazamiento.
- Modelo base: el pelo del flequillo, mechones y pelo trasero es más rígido (conserva su forma).
- Pestaña Capas: el botón para plegar Archivos usa la misma flecha que los grupos (antes un cuadrado).

## Novedades de la 0.20.1
- Al reflejar la escena hacia 1/4 las cuerdas de física se trasladan con sus anclajes (antes se agitaban de golpe).
- Capas: las líneas de los grupos son continuas aunque haya grupos dentro de otros.
- Físicas: botones «Desde la base (crece hacia arriba)» para ahoge, antenas, plumas (anclaje en la raíz, punta libre).
- Modelo base: coletas simétricas, lazo centrado y ahoge anclado en la raíz.

## Novedades de la 0.20.0
- Giro a 3/4: las capas con dibujo propio de 3/4 ya no se desplazan además del cambio de dibujo (era el salto grande).
- El collar (y cualquier cosa unida al cuello, o accesorio de cuello/cuerpo) sigue el movimiento de la cabeza como el cuello.
- Dientes y lengua solo se ven con la boca abierta (si hay un dibujo de boca abierta).
- Pasos del ojo: abierto hasta 20 % de cierre, cerrado desde 80 %; los pasos intermedios se reparten entre ambos
  (con 4 cuadros: 20–50 % el primero, 50–80 % el segundo).
- Calibración avanzada por ojo (abierto = reposo, cerrado) y botón de acceso desde la pestaña Expresiones.
  Usa el archivo `calibracion_avanzada.txt` (la calibración de la 0.19 se vuelve a hacer).
- Físicas: botones 1/2/3/5/7 para repartir anclajes por el borde superior de la capa; el flequillo y el pelo del modelo
  de ejemplo ya usan varios.
- Capas: los grupos llevan una carpeta en vez de «[grupo]» y las capas de un grupo una marca «└» a su lado.

## Novedades de la 0.19.0
- Variaciones en tres pasos: 1) editar, 2) elegir para qué sirve (**expresión facial** o **parte del cuerpo por fases**),
  3) «Mostrar como nueva capa/grupo», que queda desactivado hasta elegir la función. Como expresión facial se crea
  sola una expresión con ese nombre que usa la variación.
- Rastreo > **Calibración avanzada**: graba tus poses (ojos cerrados, entrecerrados, boca muy abierta, boca en O, boca ancha,
  sonrisa, cejas arriba/abajo, giro a cada lado) y el rastreo usa esos valores como el movimiento completo. Se guardan en
  `calibracion.txt`. Ya no hace falta que tu ojo llegue a un valor fijo para contar como cerrado.
- Carpeta `ejemplos/modelo_base`: modelo de prueba con partes separadas, expresiones, accesorios y dibujos de frente y
  3/4. Los proyectos ahora encuentran sus imágenes también junto al archivo `.livevt` (rutas relativas).
- Se añade `.gitignore` (carpeta `target`).

## Novedades de la 0.18.0
- Clic derecho: «Usar como máscara» (la añade a la lista de máscaras) y «Dibujar máscara con la pluma»
  (dibuja el contorno sobre una capa; la máscara nueva aparece en la lista de máscaras y en Capas, oculta).
- Variaciones: «Mostrar variación como nueva capa / nuevo grupo» crea una copia con los cambios aplicados.
  La capa (o el grupo) se llama como la variación y las capas de un grupo terminan en `_nombre`.
- Variaciones > propiedades rápidas: selector de parte del cuerpo.

## Novedades de la 0.17.1
- Arreglado: el panel derecho crecía solo hasta cubrir la pantalla al abrir Propiedades.
- Al cerrar con cambios sin guardar pregunta si guardarlos (Sí / No / Cancelar).
- Tras actualizar pregunta si reiniciar ahora (y si hay cambios sin guardar, si guardarlos antes).

## Novedades de la 0.17.0
- Pestaña **Variaciones**: clic derecho sobre una capa o grupo > «Preparar para variaciones».
  En la pestaña eliges el elemento, creas variaciones con nombre (+ Nueva variación copia la que ves),
  las editas con Seleccionar/Deformar o con las propiedades rápidas, y con el ojo de la lista ocultas
  las capas que no sirvan en esa variación. «Base» muestra el elemento sin cambios.
- Expresiones: cada elemento preparado tiene un menú para elegir qué variación usa esa expresión.
- Propiedades: Nombre, Grupo, Unida a e imágenes en una rejilla alineada; «Estado», «Dibujo» y «Tipo»
  con su etiqueta a la izquierda.

## Novedades de la 0.16.1 y 0.16.0
- 0.16.1: si el ayudante MediaPipe instalado es antiguo y no admite resolución, se reinicia solo sin ella.
- Propiedades > «Color y malla»: tinte (multiplica), «Colorear» (cambia el color conservando
  luces y sombras) y malla automática o manual (columnas y filas) por capa.
- Ver > «Rendimiento del programa»: barra inferior con CPU, memoria y fps de LiveVT2d solamente.
- Rastreo: resolución, cuadros por segundo y modelo de OpenSeeFace. Para que el ayudante MediaPipe
  acepte la resolución hay que volver a generarlo (Actions > «Ayudante MediaPipe») y actualizarlo.
- Pestaña Capas: los botones «+», tuerca y «Duplicar» pasan arriba de la lista; la sección
  Archivos se pliega; «CAPAS» ahora es «Capas».

## Novedades de la 0.15.0
- Pelo: flequillo, flequillo lateral, brillo, coleta, ahoge, y pelo corto por secciones
  (superior, lateral, trasera) y mechón asimétrico (con sus propias físicas).
- Accesorios (cabeza, cara, pendiente, cuello, cuerpo): al marcarlos se unen a la capa de pelo
  de su grupo y acompañan su vaivén.
- Herramienta Cadena: "los eslabones caen con física" y "alcance" (lo lejano queda fijo).
- Girar un grupo o varias capas con los tiradores de las esquinas (Mayús = pasos de 22,5°).
- Con el rastreo, el cuello sigue a la cabeza y el torso al cuello.
- Propiedades: "Grupo" con submenús anidados, "Unida a" anidado, y "Usar como máscara"
  que añade la capa a una lista; el contorno de la máscara se ve con línea verde lima intermitente.
- La tuerca abre opciones rápidas de cada pestaña.
- Corregido: una capa de pecho suelta ya no desaparece; la licencia prueba varias direcciones.

## Uso
- Importar: arrastra PNG, JPG o PSD a la ventana, o Archivo > Importar.
- Mesa: rueda = desplazar en vertical, Mayús+rueda = en horizontal, Ctrl+rueda = zoom,
  botón central o Espacio + mover el ratón = desplazamiento libre.
- Capas: la primera de la lista queda delante.
- Varias a la vez: Ctrl+clic (en la lista o en la mesa) o Mayús+clic para un rango.
- Agrupar: Ctrl+G. Desagrupar: Ctrl+Mayús+G. También con clic derecho.
- Arrastrar una capa sobre el centro de otra las une (la arrastrada sigue a la otra).
  Sobre un grupo, la mete dentro. En el borde de una fila, reordena.
  Al espacio vacío de la lista, la separa de todo.
- Renombrar: doble clic en la lista, F2 o clic derecho.
- Duplicar: Ctrl+D. "Duplicar en espejo" (Ctrl+Mayús+D) crea la copia reflejada al otro
  lado del centro y cambia ojo izquierdo por derecho.
- Reflejar en horizontal o vertical: Propiedades.
- Quitar un archivo importado: botón "x" de la lista. No borra el original del disco.

| Herramienta | Tecla | Qué hace |
|---|---|---|
| Seleccionar (azul) | V | Mover; escalar desde la esquina; rotar desde el círculo |
| Punto de anclaje (rojo) | A | Clic donde debe girar la capa |
| Cadena (verde) | C | Clic añade un eslabón, arrastrar deforma, clic derecho borra |
| Físicas (amarillo) | F | Clic añade un punto del que colgar (rombo); arrastra la punta (círculo); clic derecho quita |
| Pluma (morado) | P | Recorta zonas como capas nuevas, cada una con su anclaje |

### Deformar (naranja, D)
Arrastra los puntos de la rejilla para curvar la imagen (una ceja, una boca).
"Quitar deformación" en Propiedades la devuelve a su forma.

## Expresiones
1. Pestaña Expresiones > Nueva expresión.
2. Mueve, rota, escala o deforma las capas: se guarda en la expresión, no en la base.
   También puedes mostrar u ocultar capas solo en esa expresión.
3. "Asignar tecla": letra, número o F1–F12, sola o con Ctrl, Alt y Mayús.
4. En el modo de prueba, la tecla la activa y al repetirla se quita. Solo hay una a la vez.

En Windows las teclas funcionan aunque la ventana no tenga el foco; con Ctrl+Alt+número
es difícil activarlas sin querer.

### Pluma
1. Elige la capa y la pluma.
2. Clic pone un nodo; clic y arrastrar hace una curva.
3. Cierra con clic en el primer nodo (o Enter). Retroceso borra el último; Esc cancela.
4. Haz clic donde va el punto de anclaje (Enter = centro).

La zona queda como capa unida a la original y se puede rotar, mover o darle físicas.
Puedes dibujar otra zona enseguida. "Recortar del original" (en Propiedades) decide
si los píxeles se quitan de la capa de partida. Para rehacer una zona, elimínala y
dibújala de nuevo.

La cadena y las físicas son independientes: una capa puede tener ambas.

## Sprites y animación
1. Importa las imágenes de cada parte (o recórtalas con la pluma).
2. Márcalas con clic derecho > Parte del cuerpo, o en Propiedades.
   Cada ojo tiene: Abierto, Intermedio 1, Intermedio 2, Cerrado y Pupila.
   Izquierdo y derecho son los que se ven en pantalla. "Ambos ojos" sirve si
   los dos vienen en la misma imagen.
3. Animación > Modo de prueba (F5).

- Q guiña el izquierdo, E el derecho, Mayús cierra ambos. En Windows funcionan aunque
  la ventana no tenga el foco, así que se activan también al escribir en otro programa.
- Los intermedios son opcionales; el ojo pasa por los que existan.
- La pupila sigue al ratón dentro del ojo abierto, que debe tener **el blanco pintado**.
  En los intermedios solo se ve donde quede ese mismo blanco: pinta el párpado de otro color.
- Pecho: marca una zona de la pluma sobre el torso (no se recorta, solo lo infla) o una
  imagen suelta. Respira en el modo de prueba y con Ver > Probar movimiento.
- Boca: se abre cuando el micrófono supera el umbral.

### Físicas
- **Gravedad (cae y cuelga):** cadenas, colas, colgantes.
- **Movimiento y viento:** conserva la forma dibujada; se retrasa al moverse y
  responde al viento. Pelo corto, orejas, antenas.
- El rombo y todo lo que queda por detrás de él no se mueve.
- Puede haber varios puntos por capa; comparten los ajustes.

## Rastreo facial
Animación > Rastreo facial. Elige el rastreador, el programa y la cámara, pulsa
"Iniciar rastreador", mira al frente con la cara relajada (calibra solo) y entra en la prueba (F5).
"Calibrar" repite la calibración. "Como un espejo" hace que el modelo se mueva como tu reflejo.

Sigue: parpadeo y guiños, mirada, apertura de boca y vocales (si hiciste las formas), sonrisa
en la boca cerrada, giro, cabeceo, inclinación y cejas. Las vocales son aproximadas. Q, E, A y D
siguen funcionando y tienen prioridad.

Los dos rastreadores envían solo números a este mismo PC (puertos 11573 y 11574). No uses los dos
a la vez: comparten la cámara.

### OpenSeeFace
1. Descarga la última versión en https://github.com/emilianavt/OpenSeeFace/releases y descomprime.
2. En LiveVT2d elige `Binary\facetracker.exe` (la carpeta `models` debe quedar donde viene).

### MediaPipe
El ejecutable se crea una vez, de una de estas formas:
- **En tu PC:** instala Python 3.12 (python.org) y haz doble clic en `ayudante\construir.bat`.
  Al terminar dice «Listo» y abre `ayudante\dist\LiveVT2d-mediapipe\`. Descarga unos cientos de megas.
  El `.exe` bueno es el de `dist`; la carpeta `build` es temporal y no funciona.
- **En GitHub:** sube esta carpeta a un repositorio, pestaña Actions > "Ayudante MediaPipe" >
  Run workflow, y descarga el resultado.

Luego elige `LiveVT2d-mediapipe.exe` (no lo separes de la carpeta que lo acompaña).
Si ya tenías el ayudante de la 0.9, vuelve a crearlo para ver la malla.

### Ajustes
- **Malla:** la ventana de rastreo dibuja la cara tal como la ve la cámara, y cuántos datos llegan por segundo.
- **Suavizado** quita brusquedad (con más retraso); **Intensidad** exagera o reduce cabeza, mirada y cejas.
- **Parpadear con los dos ojos a la vez:** evita guiños involuntarios.
- **Pocos datos por segundo:** mejora la luz (muchas cámaras bajan el ritmo a oscuras). Con OpenSeeFace
  puedes probar otro formato en «Opciones extra», por ejemplo `-D 0`, `-D 1`… (`facetracker.exe -a 1` los lista).
- Si el rastreador se cierra, sus últimos mensajes aparecen en la ventana y quedan en
  `%APPDATA%\LiveVT2d\rastreador.log`.

## Herramienta y selección de puntos
El menú **Herramienta** de la barra superior cambia según la herramienta elegida y actúa sobre la capa
seleccionada: copiar de la pareja (p. ej. la otra ceja) en espejo, reflejar o restablecer deformaciones, etc.
La pareja es la capa con la misma parte del cuerpo al otro lado de la cara.

**Deformar con simetría** (en el menú Herramienta): lo que mueves a un lado se repite en espejo al otro.
También puedes copiar una mitad sobre la otra, o copiar desde cualquier otra capa.

Al deformar: **Ctrl+clic** elige varios puntos (arrastra cualquiera para moverlos juntos) y
**Alt+arrastrar** los elige con un recuadro, sin cambiar de capa.

Si creaste las «expresiones básicas» con las cejas iguales en vez de en espejo, bórralas y créalas de nuevo.

## Seleccionar: escalar y girar
- **Flechas:** escalan desde el lado contrario. Las esquinas mantienen la proporción (con **Ctrl** no) y los
  lados cambian solo el ancho o el alto. **Mayús** escala desde el centro.
- **Clic otra vez** sobre la capa: flechas curvas para girar alrededor del anclaje (**Mayús**: saltos de 22,5°).
- **Mayús+arrastrar** al mover o deformar: solo 16 direcciones. (Mayús+clic añade a la selección; Ctrl+clic quita.)

## Clic derecho, copiar y girar
- **Clic derecho** sobre la mesa abre el mismo menú que la herramienta de la barra superior, más las opciones de la selección. Con algo elegido, el clic derecho no cambia la selección.
- **Mover aquí** lleva lo elegido al punto donde hiciste clic derecho. **Pegar aquí** coloca lo copiado ahí.
- **Copiar** (Ctrl+C), **Cortar** (Ctrl+X; lo cortado se ve a media transparencia) y **Pegar** (Ctrl+V: en el cursor, o junto a lo elegido si el cursor está fuera de la mesa). El menú de capas también tiene Copiar y Pegar; pegar ahí deja las capas en el grupo de la elegida.
- **Girar 90°, 180°, 270°** en el menú de la herramienta Seleccionar y en el de capas (cada capa gira sobre su anclaje).
- **Alt + rueda del ratón** sobre la mesa elige la capa de arriba (rueda hacia delante) o la de abajo (hacia atrás) en la lista.
- Mantener el botón central o Espacio mientras arrastras mueve la mesa sin soltar lo que arrastras.
- El ojo de visibilidad está ahora a la derecha de cada fila.

## Mover objetos pequeños
Con la capa elegida (en la lista de capas) puedes moverla sin acertar encima:
- **Mantén M** y arrastra desde cualquier parte de la mesa.
- **Herramienta > Arrastrar desde cualquier parte** lo deja fijo mientras lo necesites.
- **Mayús+M** o **Herramienta > Llevar al centro de la pantalla**: la lleva al centro de lo que ves (como cortar y pegar).
- **Flechas del teclado**: 1 en 1 (Mayús: 10 en 10).
Sirve con varias capas y con grupos.

## Lista de capas
- La flecha junto a un grupo lo **pliega**; un punto «•» avisa si lo elegido está dentro. En **Capas** hay «Plegar/Desplegar todos».
- El **ojo** (o la tecla **H**) oculta o muestra capas y grupos; lo oculto se ve atenuado. «Mostrar todas las capas» en el menú Capas.

## Una parte del cuerpo con varias capas
Elige varias capas (Ctrl+clic) y asigna la parte: las agrupa y marca el grupo (por ejemplo el blanco del ojo y las pestañas inferiores como «ojo izquierdo abierto»). También puedes marcar un grupo entero. La pupila se recorta con todas ellas.

## Cara sin mandíbula
En Cara hay **Cara (sin mandíbula)**: sirve para medir el giro y la simetría, pero no se abre con la boca. Con varias capas de **Cara (mandíbula)** todas bajan juntas.

## Consola y rastreadores
- El rastreador ya no abre una ventana de terminal. **Ver > Consola** muestra lo que escribe (se pliega con la flecha del título) y también se guarda en rastreador.log.
- **Rastreo facial > Gestionar rastreadores…** instala, actualiza y borra OpenSeeFace y el ayudante de MediaPipe:
  - Se instalan en la carpeta **rastreadores** junto al programa (si no se puede escribir ahí, en la carpeta de ajustes del usuario).
  - Antes de la primera descarga se muestra la licencia; hay que aceptarla. Se puede releer con «Leer».
  - **Buscar actualizaciones** compara con la última versión publicada; **Actualizar** reemplaza la instalada.
  - **Borrar (desinstalar)** elimina la carpeta de ese rastreador. Si la ruta es una copia tuya, solo hay «Olvidar ruta».
  - **Buscar en una carpeta…** revisa esa carpeta y todas sus subcarpetas y configura lo que encuentre.
- Cada rastreador recuerda su propia ruta: al cambiar de uno a otro no hay que elegirla otra vez.
- La **cámara** se elige por nombre (la lista la da el propio rastreador). Sin lista, se usa el número. Para MediaPipe hace falta volver a crear el ayudante (Actions > Ayudante MediaPipe) para que liste las cámaras.
- El ayudante de MediaPipe se publica ejecutando en GitHub (Actions) «Ayudante MediaPipe»: crea el release «ayudante».

## Acceso directo
**Ayuda > Crear acceso directo en el escritorio** (Windows) crea `LiveVT2d.lnk` apuntando a este programa. Al actualizar sigue funcionando, porque el programa se reemplaza en el mismo sitio. Si lo mueves de carpeta, créalo otra vez.

## Actualizaciones
- Al abrir, el programa pregunta una vez a GitHub si hay una versión nueva (si no hay internet, no pasa nada).
- **Ayuda > Actualizar** la descarga, reemplaza el programa y pide reiniciar. La versión anterior se borra sola.
- Para publicar una versión (tú): sube `Cargo.toml` con el número nuevo y ejecuta
  `git tag v0.13.1` y `git push origin v0.13.1`. GitHub compila en Windows y crea el release.
  La etiqueta debe coincidir con la versión de `Cargo.toml`.

## Estados de una capa
Con un ojo o la boca seleccionados, arriba del panel derecho aparece **Estado**: cambia entre abierto,
intermedios, cerrado, o las formas de boca, sin salir de la pestaña de expresiones.

## Dividir en capas
Menú **Herramienta** (Seleccionar o Pluma) o clic derecho > **Dividir en capas**:
- **Piezas sueltas:** cada trozo del dibujo que no toca a otro pasa a su capa (en fotos sin transparencia
  se toma como fondo el color más repetido).
- **Mitad izquierda y derecha.**
- **Con la pluma:** rodeas la parte; queda suelta o unida a la original, como prefieras.
No modifica tus archivos de imagen. Se puede deshacer con Ctrl+Z.

## Pixel art
**Ver > Modo pixel art:** sin suavizado, zoom por píxeles enteros, movimiento en píxeles enteros y rejilla
(las líneas de 1 píxel aparecen al acercar). Al girar o estirar una capa los píxeles pueden verse irregulares.

## Partes del cuerpo
En Propiedades están por secciones plegables: ojos, cejas, boca, cara, pelo y cuerpo.

## Giro de la cara (A y D)
En la prueba, mantén **D** para mirar a 3/4 y **A** para 1/4.
- Con las partes marcadas hay un giro automático: nariz, ojos, cejas y boca se desplazan hacia
  el lado; orejas y pelo trasero, al contrario.
- Para ajustarlo, Propiedades > Vista del modelo: 3/4. Lo que muevas, escales, rotes o deformes
  ahí solo cambia esa vista. "Imagen 3/4" permite usar otro dibujo.
- 1/4 es el espejo de 3/4. Con **reflejar solo posiciones** (barra de la prueba o menú Ver) no se
  voltean los dibujos: cada ojo, ceja u oreja toma el movimiento del otro y conserva su aspecto
  (heterocromía, colmillos). En ese lado se usan los dibujos de frente.

## Huesos
Pestaña Huesos > "Crear desde las partes marcadas": cabeza, cejas y mandíbula. Arrastra sus
extremos en la mesa y pruébalos con los deslizadores; se ven en la pestaña y en la prueba.
Se pueden añadir huesos libres y elegir qué capas mueve cada uno. El rastreo mueve cabeza y cejas.

## Deformaciones rápidas
Parten de un dibujo en expresión relajada.
- En una ceja o boca (Propiedades): enojo, tristeza, sorpresa, sonrisa, etc.
- Expresiones > "Crear expresiones básicas": cinco expresiones de una vez.
- En la boca > "Generar A, E, I, O, U básicas". Una boca de una sola línea se curva, pero no
  puede abrirse: para A u O abiertas conviene un dibujo aparte.

## Zona segura de la pupila
Elige la pupila con Seleccionar: aparece una elipse celeste, que es hasta donde puede llegar
el **centro** de la pupila. El cuadrado de arriba la mueve, los círculos de color cambian ancho y alto y el blanco la gira.
La línea discontinua marca hasta dónde llegará el borde de la pupila, y "Previsualizar
recorrido" la hace girar por toda la zona.
"Zona automática" (Propiedades) vuelve a calcularla a partir del ojo abierto.
"Mirada en paralelo" (barra de la prueba) evita que los ojos se pongan bizcos.

## Formas de boca (A, E, I, O, U, M B P, F V, S T)
1. Elige la capa de la boca (marcada como boca cerrada o abierta).
2. Propiedades > Formas de boca > pulsa una.
3. Deforma la rejilla, o elige otro dibujo en "Dibujo", y pulsa Terminar.
   Lo mejor es que los dibujos tengan el mismo tamaño de lienzo; si no, se centran.
4. En la prueba, elige la forma en la barra inferior. "Micrófono" usa la forma A
   (o el dibujo de boca abierta) cuando hay sonido.

El programa no distingue vocales por el audio: las formas quedan listas para el rastreo facial.
Una forma sin cambios se descarta.

## Cara y mandíbula
- Marca la capa de la cara como "Cara (mandíbula)". Lo que está bajo la boca baja al abrirla;
  "Apertura" regula cuánto.
- "Pluma: marcar mandíbula" define qué parte baja: rodéala dejando el borde de arriba a la altura
  de la boca (ese borde queda quieto).
- En los dientes inferiores o la lengua marca "Sigue la mandíbula". Lo unido a ellos también baja.

## Máscaras
Propiedades > Máscara. La capa solo se ve donde la máscara tiene dibujo ("Invertir" hace lo contrario).
- **Capa o grupo:** usa su silueta, aunque esté oculta.
- **Archivo:** usa su transparencia o, si no tiene, su brillo (blanco se ve, negro no).
  Mismo tamaño que la imagen de la capa: se alinea tal cual; si no, se estira sobre el dibujo.
  Al importarlo se crea una capa: puedes eliminarla y el archivo queda en la lista.
- **Dibujar a mano:** mantén el botón y traza el contorno en la mesa; puedes hacer varios.

La máscara no sigue la deformación ni las físicas. En imágenes muy grandes puede ir lento
si la máscara y la capa se mueven una respecto de la otra.

## Tamaño de la interfaz
Opciones > 100 %, 110 % o 125 %. Se recuerda al volver a abrir.

Para ver las físicas: Ver > Probar movimiento.

## Proyectos
`.livevt` guarda el modelo y la ruta de cada imagen, no la imagen misma.
Si mueves o renombras las imágenes, el proyecto no las encontrará.

## Varita inteligente y quitar fondo (0.22)

Herramienta **Varita** (tecla W). Haz clic en la capa: selecciona los píxeles parecidos
en color y que no cruzan un salto fuerte de contraste (así se detiene en las líneas del
dibujo). Mayús suma, Alt resta. En el menú de la herramienta: tolerancia, contraste que
frena, «solo zona conectada», expandir/contraer/suavizar/rellenar huecos/invertir, y
qué hacer con la selección: borrarla de la capa, dejar solo lo seleccionado, sacarla como
capa nueva o usarla como máscara.

**Quitar el fondo** borra lo que se parece al color del borde de la imagen y está
conectado con él (con la opción de quitar también ese color donde quede encerrado).
Es no destructivo: el archivo de imagen no cambia y «Devolver lo borrado» lo recupera.
Se guarda en el proyecto (formato 16).

## Novedades de la 0.26.1

- **Capas arriba** de las pestañas, con más aire en el separador.
- **Plegar las capas a un lado** (flechas del encabezado): quedan en una tira con el nombre en vertical.
  Desde la tira, una flecha las muestra en una columna junto a las pestañas y otra las devuelve arriba.
  La flecha hacia arriba del encabezado sigue maximizando las capas a todo el panel.

## Novedades de la 0.26

- **Pestaña «Rastreo»:** ángulo máximo de la cabeza (antes fijo en 15°), cuánto siguen el cuello
  y el torso a la cabeza y fuerza del cabeceo. Los accesorios están en su «Avanzado». Se guardan con el modelo.
- **Apartados «Avanzado»** en Huesos (ángulo máximo de cada hueso, recorrido de las cejas), Paralaje
  (profundidad de nariz, ojos, cejas, boca, pelo y orejas por separado) y Expresiones (fuerza de la sonrisa).
- **Capas siempre visible** debajo de las otras pestañas, con un botón «Maximizar» para verla a todo el panel.
- **Archivos en una ventana flotante** (*Ver > Archivos*) con miniaturas y nombre; se puede minimizar y cerrar.
- **Exportar capas como PNG** (*Archivo > Exportar capas como PNG…* o el botón «Exportar PNG» de Capas):
  las capas elegidas o todas, tal como se ven (con fondo quitado y máscaras), recortadas a lo visible.

## Novedades de la 0.25.2 (y 0.25.1)

- **Pestaña «Paralaje»** (antes en Opciones) con *Profundidad de las partes*: a 0 ojos, cejas y nariz no se deslizan sobre la cara
  al girar o cabecear.
- **Anclar los costados** (misma pestaña): al cabecear, el centro de cada parte se mueve y los bordes
  se quedan en la cara (la comisura del ojo ya no sube y baja). Se guardan con el modelo.
- La barra de menús de arriba tiene ahora margen, como el panel lateral.

## Novedades de la 0.25

- **Los huesos de rastreo cuelgan de la cabeza** al crearlos (antes un labio podía quedarse
  quieto cuando la cara se movía). Si ya tienes uno suelto, ponle «Hueso padre: Cabeza».
- **Párpados:** los huesos de rastreo también se mueven con el cierre del ojo izquierdo o derecho.
- **Contornos de rastreo** (*Huesos > + Contorno de rastreo*): una nube de puntos (labios, boca
  interior, ojos, cejas) donde cada punto sigue su punto de la cara. Se crean con la cara en reposo
  ante la cámara y se arrastran a su sitio; la capa se deforma entre ellos. *Fijar reposo ahora*
  toma la cara actual como reposo.
- **Pupila bajo los párpados:** en una pupila, «Ocultar bajo los párpados» y elige el párpado
  superior e inferior; solo se ve entre ellos, siguiendo su movimiento.
- **Colores de huesos:** clic en el cuadrado de color para elegir entre 8, el nombre se pinta
  de ese color y «Ordenar por color» agrupa la lista.
- **Varita:** «Alto contraste» dibuja el borde como una línea blanca y negra intermitente.
- Más espacio entre controles y botones, y margen en el panel de la derecha.

## Novedades de la 0.24.1

- **Huesos de rastreo** (*Huesos > + Hueso de rastreo*): para labios y comisuras. Se deslizan
  de la articulación a la punta según la *boca abierta* o la *sonrisa* de la cámara, sin
  cambiar de sprite. Con «Deformar solo cerca de la articulación» la capa se curva alrededor
  de ese punto. Para separar una boca en labios, usa *Dividir en capas* y pon un hueso por labio.

## Novedades de la 0.24

- **Huesos con esqueleto.** Cada hueso puede tener un *Hueso padre*: si el padre se mueve,
  el hijo (y sus capas) lo acompaña. La lista se sangra según la jerarquía, se ordena con
  los botones ^ y v y cada hueso tiene un color (clic en el cuadrado) que también se ve en el lienzo.
- **Ignorar huesos.** En *Propiedades* de una capa, la casilla «Ignorar huesos» evita que
  cualquier hueso la mueva.
- **Ayuda contextual.** *Ayuda > Ayuda de esta pestaña y herramienta* (o **F1**) explica la
  pestaña y la herramienta elegidas; en *Huesos* incluye cómo funcionan los huesos. Solo
  existe en español e inglés (los demás idiomas ven el inglés).
- **Barra de herramientas tipo dock.** Al acercar el ratón las herramientas crecen, la elegida
  se mantiene más grande y aparece su nombre.
- Formato de proyecto 17 (los anteriores se abren igual).

## Novedades de la 0.23

- Los botones de los menús llevan icono y color según lo que hacen (rojo = borrar/quitar,
  verde = crear, azul = copiar/girar, ámbar = archivos, cian = vista…).
- Al abrir el editor aparece la misma pantalla de modelos que en el visor, con la tarjeta
  «Crear modelo nuevo». Se vuelve a ella desde *Archivo > Pantalla de modelos*.
- *Ver > Mostrar el lienzo* acepta tamaños predefinidos (hasta 3840×2160); el visor abre su
  ventana con ese tamaño y tiene *Tamaño de ventana* en su barra.
- Los huesos (cabeza, cejas…) se calculan con el dibujo visible de cada capa y no con la
  foto entera, para que el pivote no quede lejos si borraste el fondo de una capa.

## Visor (0.22)

`LiveVT2d-Visor.exe` (junto al editor) solo hace seguimiento. La primera vez pregunta el
modelo; después muestra los recientes con miniatura. Fondo gris, verde o azul croma,
imagen, o **transparente** (ventana con alfa: en OBS usa «Captura de ventana» con
«Permitir transparencia»). `H` o doble clic oculta la interfaz; clic derecho la devuelve.
«Sin bordes» y «Siempre encima» ayudan al capturar.

**Instalar y abrir:** si el visor no está junto al editor, *Ayuda > Instalar visor* lo
descarga de la última versión publicada. *Ayuda > Crear acceso directo al visor* lo deja en
el escritorio. *Animación > Abrir en visor* guarda el modelo y lo abre ahí (si aún no
tiene archivo, lo deja en `Documentos de tu usuario\LiveVT2d\Temporal`).

Si el editor está abierto con el mismo modelo, el visor avisa y ofrece **Descargar el
modelo** para que edites y guardes sin conflictos; si el archivo cambia, el visor lo
recarga solo. El editor también avisa si el visor tiene abierto el modelo.

## Límites de esta versión
- El recorte de la pupila no tiene en cuenta deformaciones del ojo.
- La pluma no rellena lo que queda bajo una zona: al moverla se ve el hueco.
- Los nodos de una zona ya creada no se pueden editar.
- Las zonas usan las mismas coordenadas en la vista 3/4.
- El giro 3/4 mueve y deforma las capas, pero no inventa lo que no está dibujado. Las cadenas y
  las físicas son las mismas que de frente.
- Las capas unidas a una capa deformada o con físicas no siguen la deformación.
- PSD: RGB o grises de 8 bits. Ignora máscaras, efectos, modos de fusión y la opacidad de los grupos.
- Sin recorte de fotos de papel: por ahora importa PNG ya recortados.

## 0.26.2
- Arreglado: el panel lateral crecía sin parar al plegar las capas (paneles anidados). Ahora la disposición es manual y el ancho del panel está limitado.
- Nuevo: Opciones > "Ancho mínimo de la mesa de trabajo" (se guarda). El panel lateral nunca puede quitarle más espacio.

## 0.26.3
- Capas con tres fases como en el diseño: 1) arriba, con + y tuerca junto al título, "|" y los botones << y ^ (maximizar); 2) plegadas como un botón vertical junto a las pestañas (v = fase 1, << = fase 3); 3) lista vertical al lado de las pestañas (v = fase 1, >> = fase 2).
- Duplicar y Exportar como PNG pasan al menú del clic derecho de una capa.
- El ancho del panel lateral ya no depende del contenido: se cambia arrastrando su borde izquierdo (respeta el ancho mínimo de la mesa de trabajo).

## 0.27.0
- Fase 2/3: el botón de capas es pequeño (no ocupa todo el alto) y el título "Capas" va girado 90° antihorario.
- Fase 3: el panel se ensancha al doble (y vuelve a su ancho al salir); separador "||" arrastrable entre capas y pestañas.
- Fase 1: separador "=" arrastrable entre capas y pestañas.
- Los ojos de visibilidad se alinean siempre al borde derecho de la lista de capas.
- La interfaz se recuerda al cerrar (interfaz.txt): fase de capas, pestaña, anchos, alto de capas y ventanas de Ver (Archivos, Consola, Rendimiento, Rastreo). El ancho mínimo de la mesa y el tamaño de la interfaz ya se guardaban.

## 0.27.1
- Arreglado: en las fases 2 y 3 el botón de capas ponía las flechas una al lado de la otra (ocupaba ~90 px en vez de 30) y empujaba las pestañas fuera del panel, por eso el título de las pestañas no saltaba de línea. Ahora las flechas van una sobre otra y el título girado debajo, como en el diseño.

## 0.27.2
- La solapa de capas (fases 2 y 3) imita la de un divisor de carpeta: pestaña con borde redondeado pegada al costado de su página (en la fase 2 la página son las pestañas; en la 3, la lista de capas), con las flechas apiladas y "Capas" girado. El separador "||" queda entre la página de capas y las pestañas.

## 0.27.3
- La solapa de capas (fases 2 y 3) se dibuja en primer plano, sobresaliendo por encima de la mesa de trabajo; se eliminó la columna de fondo que la contenía y la página ocupa todo el ancho del panel.

## 0.28.0
- Iconos de las herramientas nuevos (los dibujados en Inkscape; Físicas es ahora una manzana). Están como PNG en `assets/iconos/`.
- El texto "Lienzo del visor · ancho × alto" se dibuja al 50 % de opacidad y por debajo de las capas y de la barra de herramientas.
- Zonas inmunes a las físicas: con la herramienta Físicas, Mayús+arrastrar dibuja un círculo en la capa (el centro es el clic, el radio lo da el arrastre). Dentro no se mueve nada y el borde se desvanece hasta 1,35 veces el radio. Mayús+clic dentro de una zona la mueve; Mayús+clic derecho la quita; el menú de la herramienta tiene "Quitar las zonas inmunes". Se guardan en el proyecto.

## 0.29.0
- Fases de las capas con rectángulos exactos: el reparto con el separador "||" se aplica entero (página, pestañas, ojos y menús) y nada se sale de su sección (las pestañas ya hacen salto de línea). Las páginas tienen las cuatro esquinas redondeadas.
- Huesos: los nuevos llevan el nombre de la capa o grupo elegido; deslizador "Probar" dentro del detalle del hueso; "Lo mueve" pasa a "Se activa cuando" con frases claras; "Deformar solo cerca…" pasa a "Mover solo la zona cercana" con "Alcance" y un círculo en el lienzo que muestra hasta dónde llega.
- Herramienta Físicas: por defecto selecciona y mueve los puntos (rombo = anclaje, flecha = dirección); doble clic añade un punto con el anclaje donde hiciste clic (con la capa ya elegida); un clic en una zona inmune la elige y muestra tiradores de centro y radio (como la zona segura de las pupilas); Mayús+arrastrar crea una zona; clic derecho sobre una zona la quita.

## 0.30.0 (formato de proyecto 18)
- Separar por color automáticamente (menú de dividir de la herramienta Seleccionar/Pluma): reparte la capa en piezas de color parecido, con tolerancia, corte en bordes, tamaño mínimo y tres modos de fondo (mantener / eliminar / separar en otra capa).
- Zonas inmunes dibujadas a mano: en el menú de la herramienta Físicas, casilla «Dibujar zona inmune a mano»; arrastra para trazar el contorno. Un clic dentro la elige (tiradores en cada vértice, arrastrar dentro la mueve entera); clic derecho la quita. También en ese menú: «Un clic añade un punto».
- Cadena como huesos faciales: en el menú de la herramienta Cadena, casilla por capa. Cada punto queda fijo (ancla) o se mueve con un canal del rastreo (boca, sonrisa, ojo izquierdo/derecho) hacia un destino (rombo naranja) que se arrastra en el lienzo; deslizadores «Probar» para ver el efecto sin cámara.
- Opciones: casilla «Abrir la ventana de Archivos al iniciar» (apagada por defecto).
- La solapa de capas ya no se dibuja por encima de las ventanas flotantes.

## 0.31.0 — Lineart limpio y SVG

- **Lineart limpio** (Archivos > clic derecho en una imagen > "Crear lineart limpio…"): ventana con ajustes de contraste, gamma y saturación, detección automática por contraste local (sensibilidad, radio, límite de blanco, manchas mínimas, grosor), correcciones a mano (pincel añadir/borrar y varita añadir/quitar) y vista previa conmutable. Sin vista previa se ve el dibujo atenuado con lo detectado en rojo, lo añadido a mano en verde y lo borrado a mano en azul. Botones: "Crear capa", "Crear y dividir en capas", "Exportar a SVG…" y "Cancelar edición". El PNG se guarda junto a la imagen original como `<nombre>_lineart.png` (o en la carpeta de ajustes si no se puede).
- **SVG**: se pueden abrir y arrastrar archivos `.svg`. Si tienen varios grupos (capas de Inkscape), entra una capa por grupo; si no, una sola imagen. Se dibujan formas, trazados (curvas, arcos), transformaciones, relleno y contorno de color plano. No se admiten degradados, recortes, máscaras ni texto (conviértelo a trazado en Inkscape).
- **Exportar a SVG**: desde el editor de lineart, o con clic derecho en una imagen de Archivos o en una capa ("Exportar trazado a SVG…"): traza el contorno por transparencia (o por contraste si la imagen es opaca) como un único trazado relleno.

## 0.32.0 — Contornos del modelo y mejoras del editor de lineart

- **Contornos** (Ver > Contornos): rodean a todo el modelo; puedes poner varios (el primero queda pegado al modelo y los siguientes por fuera, p. ej. negro fino y blanco grueso = efecto pegatina; hay un botón con ese estilo). Cada uno tiene color, grosor, opacidad y desplazamiento (para usarlo como sombra). Se guardan en el proyecto y también se ven en el visor. Con opacidad menor que 1 las copias solapadas pueden verse algo más fuertes.
- **Editor de lineart**: mover la vista con botón central o Espacio + arrastrar, zoom con la rueda (centrado en el cursor); los trazos del pincel se rellenan entre posiciones.
- **Pincel de detección suave**: detecta líneas por contraste dentro del círculo; en el centro es más sensible y hacia el borde exige más contraste (sensibilidad y dureza del borde ajustables).
- **Muestra de manchas**: con la herramienta Muestra marcas un trozo de mancha y el programa marca en naranja lo parecido (color, con tolerancia; opción de tomar la mancha entera y ensanchar o reducir). "Borrar las parecidas" lo aplica como borrado a mano.
