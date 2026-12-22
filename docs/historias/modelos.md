# Historias de usuario: Modelos

**Intención:** El usuario de Zapdos tiene que esperar una versión nueva de la app para usar un modelo recién publicado, como Claude Opus 5.6.
Quiere tenerlo en el Chat, los Comandos y Ajustes sin actualizar Zapdos.
Además, quien configura Zapdos no sabe para qué sirve la key, cuándo la necesita ni cómo obtenerla, y no puede fijar cuánto razona el Modelo predeterminado.

**Origen:** Requerimiento

## Mapa

| ID | Historia | Rol | Grupo | Implementada |
|---|---|---|---|---|
| HU-01 | Disponibilidad de modelos nuevos sin actualizar Zapdos | Usuario de Zapdos | Entrada | 5/7 |
| HU-03 | Ayuda sobre la key del Proveedor | Usuario de Zapdos | Entrada | 5/7 |
| HU-04 | Esfuerzo de razonamiento predeterminado | Usuario de Zapdos | Entrada | 5/8 |
| HU-02 | Continuidad del Chat y los Comandos cuando un modelo cambia o se retira | Usuario de Zapdos | Proceso | 6/8 |

## Entrada

### HU-01: Disponibilidad de modelos nuevos sin actualizar Zapdos

**Como:** usuario de Zapdos.

**Quiero:** que el Registro de modelos se actualice solo con lo que publica el Proveedor.

**Para:** usar un modelo nuevo desde que mi key tiene acceso a él, sin esperar una versión de Zapdos.

**Criterios de aceptación:**

1. [ ] Dado que el Proveedor publica un modelo al que mi key tiene acceso, cuando Zapdos lleva abierto y con conexión un máximo de 6 horas desde la publicación, entonces puedo elegirlo en el Chat, en el Editor de comandos y como Modelo predeterminado, sin reiniciar ni actualizar Zapdos.
2. [ ] Al guardar una key válida, el Registro de modelos se actualiza sin esperar a la siguiente comprobación.
3. [x] De cada línea de modelos (Opus, Sonnet, Haiku, Fable y las que el Proveedor añada) se ofrece solo el más reciente que siga activo.
4. [x] Si una línea no tiene modelos activos pero sí alguno en desuso que aún responde, se ofrece el más reciente de ellos.
5. [x] Cada modelo ofrece solo los niveles de Esfuerzo de razonamiento Bajo, Medio y Alto que el Proveedor declara para él.
6. [x] Si la comprobación falla, no hay conexión o borro la key, se mantiene el último Registro de modelos obtenido, también después de reiniciar Zapdos.
7. [x] Mientras no se haya obtenido ningún Registro de modelos del Proveedor, se ofrecen los modelos que trae la versión instalada de Zapdos.

### HU-03: Ayuda sobre la key del Proveedor

**Como:** usuario de Zapdos.

**Quiero:** saber para qué sirve la key, cuándo la necesito y cómo obtenerla y guardarla.

**Para:** configurar la IA sin buscar la información fuera de Zapdos ni llevarme un cobro inesperado.

**Criterios de aceptación:**

1. [x] Dado que no hay una key guardada, cuando entro a configurar la IA, entonces veo la ayuda sin tener que pedirla.
2. [x] Dado que ya hay una key guardada, la ayuda queda plegada y puedo consultarla cuando quiera.
3. [x] La ayuda dice que la key hace falta para los Comandos y el Chat, y que el Historial del portapapeles y Zapdos Notes funcionan sin ella.
4. [ ] La ayuda explica los pasos para crear la key y guardarla, y me lleva a la página del Proveedor donde se crea.
5. [x] La ayuda indica que la key debe estar limitada a un solo espacio de trabajo del Proveedor, porque con una de toda la organización los Comandos y el Chat fallan.
6. [x] La ayuda dice que el Proveedor cobra el uso a la cuenta de la key, aparte de una suscripción a Claude.
7. [ ] La ayuda dice que la key se guarda en el llavero del sistema, y cuándo reemplazarla (caducó, se revocó o se filtró) o borrarla (dejar de usar la IA).

### HU-04: Esfuerzo de razonamiento predeterminado

**Como:** usuario de Zapdos.

**Quiero:** elegir en Ajustes el Esfuerzo de razonamiento junto al Modelo predeterminado.

**Para:** que cada Chat y cada Comando nuevo empiecen con el equilibrio entre calidad, espera y costo que prefiero.

**Depende de:** HU-01.

**Criterios de aceptación:**

1. [ ] Dado el Modelo predeterminado, cuando elijo su esfuerzo, entonces puedo elegir solo entre los niveles que admite.
2. [x] Mientras no elija un esfuerzo predeterminado, es Medio.
3. [ ] En Ajustes, el Chat y el Editor de comandos el esfuerzo es siempre un nivel concreto: no existe la opción «Predeterminado».
4. [x] Dado un Chat que empieza sin un Comando, cuando lo abro, entonces muestra y usa el Modelo predeterminado y el esfuerzo predeterminado.
5. [x] Dado un Comando nuevo, cuando abro el Editor de comandos, entonces el modelo y el esfuerzo predeterminados vienen ya elegidos y se guardan con el Comando.
6. [x] Cambiar los predeterminados no altera el modelo ni el esfuerzo de los Comandos que ya tienen los suyos.
7. [x] Un Comando sin esfuerzo propio usa el predeterminado, y el Editor de comandos lo muestra.
8. [ ] Con un modelo que no admite niveles de esfuerzo no se ofrece ni se muestra ninguno.

## Proceso

### HU-02: Continuidad del Chat y los Comandos cuando un modelo cambia o se retira

**Como:** usuario de Zapdos.

**Quiero:** que lo que ya configuré pase solo al modelo más reciente de su línea y me avise si ya no hay ninguno.

**Para:** estar al día sin revisar cada Comando cada vez que sale un modelo.

**Depende de:** HU-01.

**Criterios de aceptación:**

1. [x] Dado un Comando que usa un modelo, cuando el Registro de modelos ofrece uno más reciente de la misma línea, entonces el Comando se ejecuta con el más reciente.
2. [x] El Modelo predeterminado pasa igual al más reciente de su línea.
3. [x] Un Chat abierto usa el modelo más reciente de su línea desde el siguiente turno y conserva la conversación.
4. [ ] El Chat, el Editor de comandos, el launcher y Ajustes muestran el modelo que se usa de verdad.
5. [x] Si el modelo que se usa no admite el Esfuerzo de razonamiento elegido, se usa el nivel admitido más cercano y, entre dos iguales, el menor.
6. [ ] Dado un Comando cuyo modelo se retiró y cuya línea no tiene otro que ofrecer, cuando lo ejecuto, entonces no se envía y recibo un aviso con el nombre del modelo retirado que me pide elegir otro.
7. [x] Un modelo retirado no impide usar los demás Comandos ni el launcher.
8. [x] Un Comando con un modelo que el Proveedor nunca ha publicado se sigue señalando como error de configuración.

## Fuera de alcance

- Otros proveedores. El Proveedor sigue siendo solo Anthropic.
- Añadir modelos a mano. Reintroduce combinaciones sin comprobar.
- Fijar una versión concreta de un modelo. Se eligió que todo avance solo al más reciente de su línea.
