import 'package:material_ui/material_ui.dart';

abstract final class AppRadii {
  static const double standard = 12;

  static const Radius radius = Radius.circular(standard);

  static const BorderRadius borderRadius = BorderRadius.all(radius);

  static const BorderRadius pill = BorderRadius.all(Radius.circular(999));
}
