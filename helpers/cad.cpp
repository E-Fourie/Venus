// CAD files, through OpenCascade: STEP, IGES and BREP to each other (keeping true curves) or to triangles.
//   venus-cad convert IN step|iges|brep OUT step|iges|brep
//   venus-cad mesh IN step|iges|brep OUT      (what mesh.rs calls "raw")
#include <BRepBndLib.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <IGESControl_Controller.hxx>
#include <IGESControl_Reader.hxx>
#include <IGESControl_Writer.hxx>
#include <Interface_Static.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <STEPControl_Reader.hxx>
#include <STEPControl_Writer.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <cstdint>
#include <cstdio>
#include <fstream>
#include <iostream>
#include <string>
#include <vector>

struct Failure { std::string why; };

static TopoDS_Shape load(const std::string &path, const std::string &kind) {
  TopoDS_Shape s;
  bool ok = false;
  if (kind == "brep") {
    BRep_Builder b;
    ok = BRepTools::Read(s, path.c_str(), b);
  } else if (kind == "step") {
    STEPControl_Reader r;
    ok = r.ReadFile(path.c_str()) == IFSelect_RetDone && r.TransferRoots() > 0;
    if (ok) s = r.OneShape();
  } else if (kind == "iges") {
    IGESControl_Reader r;
    ok = r.ReadFile(path.c_str()) == IFSelect_RetDone && r.TransferRoots() > 0;
    if (ok) s = r.OneShape();
  }
  if (!ok) throw Failure{"Couldn't read this CAD file."};
  if (s.IsNull() || !TopExp_Explorer(s, TopAbs_FACE).More())
    throw Failure{"There's no 3D shape in this file. If it's an assembly, its parts may be in other files."};
  return s;
}

static void save(const TopoDS_Shape &s, const std::string &path, const std::string &kind) {
  bool ok = false;
  if (kind == "brep") ok = BRepTools::Write(s, path.c_str());
  else if (kind == "step") {
    STEPControl_Writer w;
    ok = w.Transfer(s, STEPControl_AsIs) == IFSelect_RetDone && w.Write(path.c_str()) == IFSelect_RetDone;
  } else if (kind == "iges") {
    IGESControl_Writer w("MM", 1); // 1: as solids, not loose surfaces
    ok = w.AddShape(s);
    w.ComputeModel();
    ok = ok && w.Write(path.c_str());
  }
  if (!ok) throw Failure{"Couldn't save this CAD file."};
}

static void mesh(const TopoDS_Shape &s, const std::string &path) {
  Bnd_Box box;
  BRepBndLib::Add(s, box);
  double size = box.IsVoid() ? 1 : std::sqrt(box.SquareExtent());
  // Curves become triangles within two thousandths of the model's size: smooth to print, small enough to open.
  BRepMesh_IncrementalMesh(s, std::max(size * 0.0005, 1e-4), Standard_False, 0.3, Standard_True);
  std::vector<double> points;
  std::vector<uint32_t> faces;
  for (TopExp_Explorer e(s, TopAbs_FACE); e.More(); e.Next()) {
    const TopoDS_Face &f = TopoDS::Face(e.Current());
    TopLoc_Location at;
    Handle(Poly_Triangulation) t = BRep_Tool::Triangulation(f, at);
    if (t.IsNull()) continue;
    uint32_t base = points.size() / 3;
    for (int i = 1; i <= t->NbNodes(); i++) {
      gp_Pnt p = t->Node(i).Transformed(at.Transformation());
      points.insert(points.end(), {p.X(), p.Y(), p.Z()});
    }
    bool flip = (f.Orientation() == TopAbs_REVERSED) != (at.Transformation().VectorialPart().Determinant() < 0);
    for (int i = 1; i <= t->NbTriangles(); i++) {
      int a, b, c;
      t->Triangle(i).Get(a, b, c);
      if (flip) std::swap(b, c);
      faces.insert(faces.end(), {base + a - 1, base + b - 1, base + c - 1});
    }
  }
  std::ofstream o(path, std::ios::binary);
  uint32_t n = points.size() / 3, k = faces.size() / 3;
  o.write((char *)&n, 4).write((char *)points.data(), points.size() * 8);
  o.write((char *)&k, 4).write((char *)faces.data(), faces.size() * 4);
  if (!o.flush()) throw Failure{"Couldn't save here."};
}

int main(int n, char **v) {
  Message::DefaultMessenger()->ChangePrinters().Clear(); // OpenCascade talks a lot
  std::vector<std::string> a(v + 1, v + n);
  try {
    IGESControl_Controller::Init();
    if (a.size() == 5 && a[0] == "convert") save(load(a[1], a[2]), a[3], a[4]);
    else if (a.size() == 4 && a[0] == "mesh") mesh(load(a[1], a[2]), a[3]);
    else throw Failure{"Unknown request."};
    std::fflush(nullptr);
    std::_Exit(0); // skip tidying up a large model piece by piece; it's all about to go anyway
  } catch (const Failure &f) {
    std::cerr << f.why;
  } catch (const Standard_Failure &) {
    std::cerr << "This CAD file has something in it that can't be read.";
  } catch (...) {
    std::cerr << "This CAD file couldn't be converted.";
  }
  return 1;
}
